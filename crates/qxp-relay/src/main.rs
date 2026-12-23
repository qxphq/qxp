//! The `qxp-relay` command: operator commands (serve, provision, mailboxes,
//! ban), the push sender (`push_worker`, §6), and the expiry purge task it
//! starts.

use qxp_protocol::types::ProvisioningRecord;
use qxp_protocol::{b64, cbor, origin};
use qxp_relay::push::{PushJob, vapid_header};
use qxp_relay::{DEFAULT_LIMITS, Relay, router, system_clock};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage:
  qxp-relay serve --db PATH --listen ADDR
      Serve plain HTTP on ADDR (e.g. 127.0.0.1:8080). Put a TLS proxy in front:
      clients only accept https:// origins. With QXP_PUSH_SUBJECT set to a
      contact for push services (https://<host> or mailto:...), it also
      sends Web Push wake-ups.
  qxp-relay provision --db PATH --origin ORIGIN
      Create a one-time provisioning invite and print the provisioning record
      as unpadded base64url of its CBOR. Needed only for the first member:
      every invitation a member makes also lets one new person join.
  qxp-relay mailboxes --db PATH
      List every mailbox: when it joined, whose invitation brought it in
      (\"operator\" for a provisioning record), and whether it is banned.
  qxp-relay ban --db PATH MAILBOX_ID
      Remove a mailbox for good: its messages, its access, and invitations
      it made that nobody used yet. The app shows a contact's mailbox ID in
      the contact's info.";

/// `YYYY-MM-DD HH:MM` UTC from Unix milliseconds.
fn utc(ms: u64) -> String {
    let (days, secs) = ((ms / 1000 / 86_400) as i64, ms / 1000 % 86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs / 60 % 60)
}

fn random32() -> Result<[u8; 32], String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| e.to_string())?;
    Ok(b)
}

/// Sends pushes one by one: an empty Web Push (§6), so the push service
/// learns nothing but that something arrived. Forgets devices whose
/// subscription is gone.
fn push_worker(relay: Arc<Relay>, subject: String, mut jobs: tokio::sync::mpsc::UnboundedReceiver<PushJob>) {
    // No redirects: the allowlist's hosts are the only ones pushed to.
    let http: ureq::Agent =
        ureq::Agent::config_builder().http_status_as_error(false).max_redirects(0).timeout_global(Some(Duration::from_secs(15))).build().into();
    let key = relay.push_signing_key().expect("push is on").clone();
    while let Some(job) = jobs.blocking_recv() {
        let auth = vapid_header(&key, &subject, &job.endpoint, (system_clock())());
        let res = http.post(&job.endpoint).header("authorization", &auth).header("ttl", "86400").header("urgency", "high").send_empty();
        // One line per push, with the push service's host and answer: no
        // message content, mailbox, or endpoint path.
        let host = job.endpoint.split('/').nth(2).unwrap_or("?");
        match res.map(|r| r.status().as_u16()) {
            Ok(s @ (404 | 410)) => {
                eprintln!("push to {host}: {s}, subscription dropped");
                let _ = relay.drop_push(&job);
            }
            Ok(s) => eprintln!("push to {host}: {s}"),
            Err(e) => eprintln!("push to {host} failed: {e}"),
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().ok_or(USAGE)?;
    let opt = |name: &str| -> Result<&str, String> {
        let i = args.iter().position(|a| a == name).ok_or(format!("missing {name}\n{USAGE}"))?;
        args.get(i + 1).map(String::as_str).ok_or(format!("missing value for {name}"))
    };
    let open = || -> Result<Relay, String> {
        let conn = rusqlite::Connection::open(opt("--db")?).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
        // An operator command and serve wait for each other's write lock.
        conn.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
        Relay::open(conn, DEFAULT_LIMITS, system_clock()).map_err(|e| e.to_string())
    };
    match cmd.as_str() {
        "provision" => {
            let origin = opt("--origin")?;
            if !origin::is_valid_origin(origin) {
                return Err(format!("invalid relay origin: {origin}"));
            }
            let cap = random32()?;
            open()?.add_invite(&cap).map_err(|e| format!("{e:?}"))?;
            println!("{}", b64::encode(&cbor::to_vec(&ProvisioningRecord::new(origin.into(), cap))));
            Ok(())
        }
        "mailboxes" => {
            for m in open()?.members().map_err(|e| format!("{e:?}"))? {
                let joined = m.joined_at.map_or("joined before records".into(), |t| format!("joined {}", utc(t)));
                let by = match (m.joined_at, m.invited_by) {
                    (_, Some(b)) => format!("invited by {}", b64::encode(&b)),
                    (Some(_), None) => "invited by operator".into(),
                    (None, None) => String::new(),
                };
                let banned = if m.banned { "  BANNED" } else { "" };
                println!("{}  {joined}  {by}{banned}", b64::encode(&m.mailbox));
            }
            Ok(())
        }
        "ban" => {
            let id = args.iter().skip(1).find(|a| !a.starts_with("--") && Some(a.as_str()) != opt("--db").ok());
            let id = id.and_then(|a| b64::decode32(a)).ok_or(format!("missing or invalid MAILBOX_ID\n{USAGE}"))?;
            if !open()?.ban(&id).map_err(|e| format!("{e:?}"))? {
                return Err("no such mailbox".into());
            }
            println!("banned {}", b64::encode(&id));
            Ok(())
        }
        "serve" => {
            let listen = opt("--listen")?.to_owned();
            let mut relay = open()?;
            let subject = std::env::var("QXP_PUSH_SUBJECT").ok().filter(|s| !s.is_empty());
            if let Some(s) = subject.as_ref().filter(|s| !(s.starts_with("https://") || s.starts_with("mailto:")) || s.contains(['"', '\\'])) {
                return Err(format!("QXP_PUSH_SUBJECT must be https://... or mailto:..., not {s}"));
            }
            let jobs = match &subject {
                Some(_) => Some(relay.enable_push(random32()?).map_err(|e| e.to_string())?),
                None => None,
            };
            let relay = Arc::new(relay);
            if let (Some(subject), Some(jobs)) = (subject, jobs) {
                let r = relay.clone();
                std::thread::spawn(move || push_worker(r, subject, jobs));
                eprintln!("qxp-relay sends pushes as {}", std::env::var("QXP_PUSH_SUBJECT").unwrap_or_default());
            }
            tokio::runtime::Runtime::new().map_err(|e| e.to_string())?.block_on(async move {
                let purger = relay.clone();
                tokio::spawn(async move {
                    let mut tick = tokio::time::interval(Duration::from_secs(60));
                    loop {
                        tick.tick().await;
                        if let Err(e) = purger.purge_expired() {
                            eprintln!("purge failed: {e:?}");
                        }
                    }
                });
                let listener = tokio::net::TcpListener::bind(&listen).await.map_err(|e| e.to_string())?;
                eprintln!("qxp-relay listening on {listen}");
                axum::serve(listener, router(relay))
                    .with_graceful_shutdown(async {
                        tokio::signal::ctrl_c().await.ok();
                    })
                    .await
                    .map_err(|e| e.to_string())
            })
        }
        _ => Err(USAGE.into()),
    }
}
