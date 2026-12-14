//! End to end: two profiles with two devices each, on a local relay,
//! complete a handshake, direct messages, a group, a block, and a recovery.
//! Every step runs the `qxp` binary cargo built against the real relay
//! router, served in-process over local HTTP.

use qxp_protocol::types::ProvisioningRecord;
use qxp_protocol::{b64, cbor};
use qxp_relay::{DEFAULT_LIMITS, Relay, router, system_clock};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

struct Net {
    relay: Arc<Relay>,
    origin: String,
    dir: PathBuf,
}

impl Net {
    fn start() -> Self {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let conn = rusqlite::Connection::open(dir.join("relay.db")).unwrap();
        let relay = Arc::new(Relay::open(conn, DEFAULT_LIMITS, system_clock()).unwrap());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let served = relay.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                axum::serve(listener, router(served)).await.unwrap();
            });
        });
        Net { relay, origin: format!("https://127.0.0.1:{port}"), dir }
    }

    fn record(&self) -> String {
        static N: AtomicU8 = AtomicU8::new(0);
        let cap = [N.fetch_add(1, Ordering::SeqCst); 32];
        self.relay.add_invite(&cap).unwrap();
        b64::encode(&cbor::to_vec(&ProvisioningRecord::new(self.origin.clone(), cap)))
    }

    /// Runs `qxp --dir <dev> args...`, asserting success; returns stdout.
    fn qxp(&self, dev: &str, args: &[&str]) -> String {
        self.qxp_stdin(dev, args, "")
    }

    fn qxp_stdin(&self, dev: &str, args: &[&str], stdin: &str) -> String {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qxp"))
            .arg("--dir")
            .arg(self.dir.join(dev))
            .args(args)
            .env("QXP_PLAIN_HTTP", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{dev} {args:?} failed:\n{stderr}");
        eprintln!("{dev} {args:?}\n{stdout}{stderr}");
        stdout
    }

    fn texts(&self, dev: &str, target: &str) -> Vec<String> {
        self.qxp(dev, &["messages", target]).lines().map(|l| l.split_once(' ').unwrap().1.to_string()).collect()
    }
}

fn line_with<'a>(out: &'a str, prefix: &str) -> &'a str {
    out.lines().find_map(|l| l.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in:\n{out}"))
}

#[test]
fn two_profiles_two_devices() {
    let net = Net::start();

    // Alice: first device provisions; Bob: first device provisions, the
    // second recovers right away.
    // Bob's folder already exists, open to others: the CLI closes it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(net.dir.join("b1")).unwrap();
        std::fs::set_permissions(net.dir.join("b1"), std::fs::Permissions::from_mode(0o775)).unwrap();
    }
    let alice_phrase = net.qxp("a1", &["create"]);
    net.qxp("a1", &["provision", &net.record()]);
    net.qxp("a1", &["profile", "--name", "alice"]);
    let bob_phrase = net.qxp("b1", &["create"]);
    #[cfg(unix)]
    for dev in ["a1", "b1"] {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(net.dir.join(dev)).unwrap().permissions().mode() & 0o777, 0o700, "{dev}");
    }
    net.qxp("b1", &["provision", &net.record()]);
    net.qxp("b1", &["profile", "--name", "bob"]);
    net.qxp_stdin("b2", &["recover", &net.origin], &bob_phrase);
    assert_eq!(line_with(&net.qxp("b2", &["whoami"]), "name "), "bob");

    // Handshake.
    let invite = net.qxp("a1", &["invite"]);
    let invite = line_with(&invite, "invite ");
    net.qxp("b1", &["accept", invite]);
    net.qxp("a1", &["sync"]);
    net.qxp("b1", &["sync"]);
    let alice = line_with(&net.qxp("a1", &["whoami"]), "profile ").to_string();
    let bob = line_with(&net.qxp("b1", &["whoami"]), "profile ").to_string();
    assert_eq!(net.qxp("a1", &["peers"]).trim(), format!("{bob} bob"));
    assert_eq!(net.qxp("b1", &["peers"]).trim(), format!("{alice} alice"));
    assert_eq!(net.qxp("b2", &["peers"]).trim(), format!("{alice} alice"));

    // Direct messages, both ways, seen on every device of both sides.
    net.qxp("b1", &["send", "alice", "hi alice"]);
    net.qxp("a1", &["send", "bob", "hi bob"]);
    net.qxp("b2", &["send", "alice", "from bob's phone"]);
    let dm = ["me: hi alice", "alice: hi bob", "me: from bob's phone"];
    assert_eq!(net.texts("b1", "alice"), dm);
    assert_eq!(net.texts("b2", "alice"), dm);
    assert_eq!(net.texts("a1", "bob"), ["bob: hi alice", "me: hi bob", "bob: from bob's phone"]);

    // Recovery: Alice's second device restores her peers by device sync and
    // takes part from then on.
    net.qxp_stdin("a2", &["recover", &net.origin], &alice_phrase);
    net.qxp("a1", &["sync"]);
    net.qxp("a2", &["sync"]);
    assert_eq!(net.qxp("a2", &["peers"]).trim(), format!("{bob} bob"));
    net.qxp("a2", &["send", "bob", "new laptop"]);
    assert_eq!(net.texts("b1", "alice").last().unwrap(), "alice: new laptop");
    assert_eq!(net.texts("a1", "bob").last().unwrap(), "me: new laptop");

    // Group: Alice's laptop creates it; Bob joins on his phone.
    let gid = net.qxp("a2", &["group-create", "club", "bob"]).trim().to_string();
    net.qxp("b1", &["sync"]);
    assert!(net.qxp("b2", &["groups"]).starts_with(&format!("{gid} pending club")));
    net.qxp("b2", &["group-join", "club"]);
    net.qxp("a1", &["sync"]);
    net.qxp("a2", &["sync"]);
    net.qxp("b1", &["sync"]);
    assert!(net.qxp("b1", &["groups"]).starts_with(&format!("{gid} joined club")));
    net.qxp("b1", &["send", "club", "hello club"]);
    net.qxp("a1", &["send", "club", "welcome"]);
    for dev in ["a2", "b2"] {
        let texts = net.texts(dev, "club");
        assert_eq!(texts.len(), 2, "{dev}: {texts:?}");
        assert!(texts[0].ends_with("hello club") && texts[1].ends_with("welcome"), "{dev}: {texts:?}");
    }

    // Files (§2.4): Bob's phone sends a photo; Alice's laptop saves it.
    let photo: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let src = net.dir.join("photo.jpg");
    std::fs::write(&src, &photo).unwrap();
    net.qxp("b2", &["send-file", "alice", src.to_str().unwrap(), "the", "view"]);
    let listed = net.texts("a2", "bob");
    let last = listed.last().unwrap().clone();
    assert!(last.starts_with("bob: the view [file ") && last.ends_with(" photo.jpg image/jpeg 200000 bytes]"), "{last}");
    let mid = last.split(' ').nth(4).unwrap();
    let dst = net.dir.join("saved.jpg");
    net.qxp("a2", &["save-file", mid, dst.to_str().unwrap()]);
    assert_eq!(std::fs::read(&dst).unwrap(), photo);
    net.qxp("a1", &["sync"]);

    // Block: Alice's phone blocks Bob; his messages no longer arrive.
    net.qxp("a1", &["block", "bob"]);
    net.qxp("a2", &["sync"]);
    assert_eq!(net.qxp("a2", &["peers"]).trim(), format!("{bob} bob blocked"));
    net.qxp("b2", &["send", "alice", "are you there?"]);
    net.qxp("a1", &["sync"]);
    for dev in ["a1", "a2"] {
        assert_eq!(net.texts(dev, "bob").last().unwrap(), &last, "{dev}");
    }
}
