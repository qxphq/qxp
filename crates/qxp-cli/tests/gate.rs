//! End to end, against the cargo-built `qxp-cli` binary and the real relay
//! router served in-process over local HTTP: provisioning from a record and
//! from an invitation, the unprovisioned error, two profiles with two devices
//! each (handshake, device sync, direct messages, a group and its notices, a
//! block, a recovery, files, replies, reactions, edits, deletes, stdin text),
//! `unread` and `unread --wait`, and the refusal path. No network: a scratch
//! folder under `CARGO_TARGET_TMPDIR` holds each relay database and profile.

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
        static DIRS: AtomicU8 = AtomicU8::new(0);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gate-{}-{}", std::process::id(), DIRS.fetch_add(1, Ordering::SeqCst)));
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

    /// Runs `qxp-cli --dir <dev> args...`, asserting success; returns stdout.
    fn qxp(&self, dev: &str, args: &[&str]) -> String {
        self.qxp_stdin(dev, args, "")
    }

    fn raw(&self, dev: &str, args: &[&str], stdin: &str) -> std::process::Output {
        let mut child = Command::new(env!("CARGO_BIN_EXE_qxp-cli"))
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
        child.wait_with_output().unwrap()
    }

    fn qxp_stdin(&self, dev: &str, args: &[&str], stdin: &str) -> String {
        let out = self.raw(dev, args, stdin);
        let stdout = String::from_utf8(out.stdout).unwrap();
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{dev} {args:?} failed:\n{stderr}");
        eprintln!("{dev} {args:?}\n{stdout}{stderr}");
        stdout
    }

    /// Runs `qxp-cli`, expecting failure; returns stderr.
    fn qxp_fail(&self, dev: &str, args: &[&str]) -> String {
        self.qxp_fail_stdin(dev, args, "")
    }

    fn qxp_fail_stdin(&self, dev: &str, args: &[&str], stdin: &str) -> String {
        let out = self.raw(dev, args, stdin);
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success(), "{dev} {args:?} should have failed:\n{stderr}");
        eprintln!("{dev} {args:?} failed as expected\n{stderr}");
        stderr
    }

    fn texts(&self, dev: &str, target: &str) -> Vec<String> {
        // ID, date, and time first: then who and the text.
        self.qxp(dev, &["messages", target]).lines().map(|l| l.splitn(4, ' ').nth(3).unwrap().to_string()).collect()
    }
}

fn line_with<'a>(out: &'a str, prefix: &str) -> &'a str {
    out.lines().find_map(|l| l.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in:\n{out}"))
}

#[test]
fn recover_then_provision_creates_the_mailbox() {
    let net = Net::start();

    // A fresh phrase recovered to a relay that never saw it: the mailbox
    // does not exist, and every network command says so instead of
    // exiting 0 on the relay's 401.
    let phrase = net.qxp("src", &["create"]);
    let err = net.qxp_fail("src", &["sync"]);
    assert!(err.contains("mailbox not registered"), "{err}");
    let err = net.qxp_fail_stdin("r1", &["recover", &net.origin], &phrase);
    assert!(err.contains("mailbox not registered") && err.contains("401"), "{err}");
    let err = net.qxp_fail("r1", &["sync"]);
    assert!(err.contains("mailbox not registered"), "{err}");

    // An invitation from someone on the relay: accepting before the mailbox
    // exists names the remedy.
    net.qxp("a1", &["create"]);
    net.qxp("a1", &["provision", &net.record()]);
    net.qxp("a1", &["profile", "--name", "alice"]);
    let invite = net.qxp("a1", &["invite"]);
    let err = net.qxp_fail("r1", &["accept", invite.trim()]);
    assert!(err.contains("mailbox not registered"), "{err}");

    // Provisioning from the invitation creates the mailbox; a restored
    // device that does not know its profile yet cannot answer the inviter
    // (§1.2) until the user sets the profile, then accepts.
    let err = net.qxp_fail("r1", &["provision", invite.trim()]);
    assert!(err.contains("profile"), "{err}");
    assert_eq!(line_with(&net.qxp("r1", &["whoami"]), "relay ").trim(), net.origin);
    net.qxp("r1", &["profile", "--name", "r1"]);
    net.qxp("r1", &["accept", invite.trim()]);
    net.qxp("a1", &["sync"]);
    net.qxp("r1", &["sync"]);
    let r1 = line_with(&net.qxp("r1", &["whoami"]), "profile ").to_string();
    let alice = line_with(&net.qxp("a1", &["whoami"]), "profile ").to_string();
    assert_eq!(net.qxp("r1", &["peers"]).trim(), format!("{} alice", &alice[..8]));
    assert!(!net.qxp("r1", &["peers"]).contains("pending"));
    net.qxp("r1", &["send", "alice", "hello from r1"]);
    net.qxp("a1", &["sync"]);
    assert!(net.texts("a1", &r1[..8]).last().unwrap().ends_with("hello from r1"));

    // And from an operator's provisioning record after recover.
    let phrase = net.qxp("src2", &["create"]);
    let err = net.qxp_fail_stdin("r2", &["recover", &net.origin], &phrase);
    assert!(err.contains("mailbox not registered"), "{err}");
    net.qxp("r2", &["provision", &net.record()]);
    assert_eq!(net.qxp("r2", &["sync"]), "");
}

#[test]
fn moving_a_profile_to_another_relay_adds_the_inviter() {
    let first = Net::start();
    let second = Net::start();
    first.qxp("a1", &["create"]);
    first.qxp("a1", &["provision", &first.record()]);
    first.qxp("a1", &["profile", "--name", "alice"]);
    first.qxp("c1", &["create"]);
    first.qxp("c1", &["provision", &second.record()]);
    first.qxp("c1", &["profile", "--name", "carol"]);
    let invite = first.qxp("c1", &["invite"]);
    first.qxp("a1", &["move-relay", invite.trim()]);
    first.qxp("c1", &["sync"]);
    first.qxp("a1", &["sync"]);
    assert_eq!(line_with(&first.qxp("a1", &["whoami"]), "relay ").trim(), second.origin);
    assert_eq!(first.qxp("a1", &["peers"]).trim(), format!("{} carol", &line_with(&first.qxp("c1", &["whoami"]), "profile ")[..8]));
    assert_eq!(first.qxp("c1", &["peers"]).trim(), format!("{} alice", &line_with(&first.qxp("a1", &["whoami"]), "profile ")[..8]));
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
    let invite = invite.trim();
    net.qxp("b1", &["accept", invite]);
    net.qxp("a1", &["sync"]);
    net.qxp("b1", &["sync"]);
    let alice = line_with(&net.qxp("a1", &["whoami"]), "profile ").to_string();
    let bob = line_with(&net.qxp("b1", &["whoami"]), "profile ").to_string();
    // Listed by their first 8 characters.
    let (alice, bob) = (&alice[..8], &bob[..8]);
    assert_eq!(net.qxp("a1", &["peers"]).trim(), format!("{bob} bob"));
    assert_eq!(net.qxp("b1", &["peers"]).trim(), format!("{alice} alice"));
    assert_eq!(net.qxp("b2", &["peers"]).trim(), format!("{alice} alice"));

    // Direct messages, both ways, seen on every device of both sides.
    net.qxp("b1", &["send", "alice", "hi alice"]);
    net.qxp("a1", &["send", "bob", "hi bob"]);
    net.qxp("b2", &["send", "alice", "from bob's phone"]);
    let dm = ["me → alice: hi alice", "alice: hi bob", "me → alice: from bob's phone"];
    assert_eq!(net.texts("b1", "alice"), dm);
    assert_eq!(net.texts("b2", "alice"), dm);
    assert_eq!(net.texts("a1", "bob"), ["bob: hi alice", "me → bob: hi bob", "bob: from bob's phone"]);

    // Recovery: Alice's second device restores her peers by device sync and
    // takes part from then on.
    net.qxp_stdin("a2", &["recover", &net.origin], &alice_phrase);
    net.qxp("a1", &["sync"]);
    net.qxp("a2", &["sync"]);
    assert_eq!(net.qxp("a2", &["peers"]).trim(), format!("{bob} bob"));
    net.qxp("a2", &["send", "bob", "new laptop"]);
    assert_eq!(net.texts("b1", "alice").last().unwrap(), "alice: new laptop");
    assert_eq!(net.texts("a1", "bob").last().unwrap(), "me → bob: new laptop");

    // Group: Alice's laptop creates it; Bob joins on his phone.
    let gid = net.qxp("a2", &["group-create", "club", "bob"]).trim().to_string();
    net.qxp("b1", &["sync"]);
    assert!(net.qxp("b2", &["groups"]).starts_with(&format!("{gid} pending club")));
    net.qxp("b2", &["group-join", "club"]);
    net.qxp("a1", &["sync"]);
    net.qxp("a2", &["sync"]);
    net.qxp("b1", &["sync"]);
    assert!(net.qxp("b1", &["groups"]).starts_with(&format!("{gid} joined club")));
    // A notice is never unread (§5.3).
    let unread = net.qxp("b2", &["unread"]);
    assert!(!unread.contains("joined"), "{unread}");
    net.qxp("b1", &["send", "club", "hello club"]);
    net.qxp("a1", &["send", "club", "welcome"]);
    // Each device keeps the group notices as chat lines (§5.3), never
    // unread, never sent as history: the one for Bob's joining comes first.
    for dev in ["a2", "b2"] {
        let texts = net.texts(dev, "club");
        assert_eq!(texts.len(), 3, "{dev}: {texts:?}");
        assert!(texts[0].contains("joined"), "{dev}: {texts:?}");
        assert!(texts[1].ends_with("hello club") && texts[2].ends_with("welcome"), "{dev}: {texts:?}");
    }
    net.qxp("a2", &["group-members", "club"]);
    net.qxp("a2", &["sync"]);
    net.qxp("b2", &["sync"]);
    let a2_club = net.qxp("a2", &["messages", "club"]);
    assert!(a2_club.contains("bob is no longer in the group"), "{a2_club}");
    let b2_club = net.qxp("b2", &["messages", "club"]);
    assert!(b2_club.contains("You are no longer in the group"), "{b2_club}");

    // Files (§2.4): Bob's phone sends a photo; Alice's laptop saves it.
    let photo: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    let src = net.dir.join("photo.jpg");
    std::fs::write(&src, &photo).unwrap();
    net.qxp("b2", &["send-file", "alice", src.to_str().unwrap(), "the", "view"]);
    let listed = net.texts("a2", "bob");
    let last = listed.last().unwrap().clone();
    assert_eq!(last, "bob: the view [file photo.jpg image/jpeg 196 KB]");
    let mid = net.qxp("a2", &["messages", "bob", "--last", "1"]).split(' ').next().unwrap().to_string();
    let dst = net.dir.join("saved.jpg");
    net.qxp("a2", &["save-file", &mid, dst.to_str().unwrap()]);
    assert_eq!(std::fs::read(&dst).unwrap(), photo);
    net.qxp("a1", &["sync"]);

    // Agents: unread shows each new message once, and waits for one.
    net.qxp("a1", &["unread"]);
    assert_eq!(net.qxp("a1", &["unread"]), "");
    net.qxp("b1", &["send", "alice", "ping"]);
    let unread = net.qxp("a1", &["unread", "bob"]);
    let ping = unread.split(' ').next().unwrap().to_string();
    assert!(unread.trim_end().ends_with(" bob: ping"), "{unread}");
    assert_eq!(net.qxp("a1", &["unread"]), "");
    std::thread::scope(|s| {
        let waiting = s.spawn(|| net.qxp("a1", &["unread", "--wait", "20"]));
        for _ in 0..500 {
            if net.relay.waits() > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(net.relay.waits() > 0, "the waiter never started a read");
        net.qxp("b2", &["send", "alice", "still there?"]);
        let got = waiting.join().unwrap();
        assert!(got.trim_end().ends_with(" bob: still there?"), "{got}");
    });
    // A reply, a reaction, an edit, text from stdin, a delete.
    let pong = net.qxp("a1", &["send", "bob", "pong", "--reply", &ping]).trim().to_string();
    net.qxp("a1", &["typing", "bob"]);
    net.qxp("b1", &["sync"]);
    net.qxp("b1", &["react", &pong, "👍"]);
    net.qxp("a1", &["edit", &pong, "pong!"]);
    net.qxp("a1", &["sync"]);
    assert_eq!(net.texts("b1", "alice").last().unwrap(), &format!("alice: pong! (reply to {ping}) (edited) {{👍 me}}"));
    assert_eq!(net.texts("a1", "bob").last().unwrap(), &format!("me → bob: pong! (reply to {ping}) (edited) {{👍 bob}}"));
    let lines = net.qxp_stdin("a1", &["send", "bob", "-"], "two\nlines \\o/\n").trim().to_string();
    assert_eq!(net.texts("b1", "alice").last().unwrap(), "alice: two\\nlines \\\\o/");
    net.qxp("a1", &["delete", &lines]);
    assert_eq!(net.texts("b1", "alice").last().unwrap(), "alice: (deleted)");
    let last = net.texts("a2", "bob").last().unwrap().clone();

    // Block: Alice's phone blocks Bob; his messages no longer arrive, and
    // the relay's refusal is an error, not silence.
    net.qxp("a1", &["block", "bob"]);
    net.qxp("a2", &["sync"]);
    assert_eq!(net.qxp("a2", &["peers"]).trim(), format!("{bob} bob (blocked)"));
    let err = net.qxp_fail("b2", &["send", "alice", "are you there?"]);
    assert!(err.contains("401"), "{err}");
    net.qxp("a1", &["sync"]);
    for dev in ["a1", "a2"] {
        assert_eq!(net.texts(dev, "bob").last().unwrap(), &last, "{dev}");
    }
}
