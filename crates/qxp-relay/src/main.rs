//! The `qxp-relay` command: operator commands (serve, provision, mailboxes,
//! ban), the push sender (`push_worker`, §6), and the expiry purge task it
//! starts.

use qxp_protocol::types::{Limits, ProvisioningRecord};
use qxp_protocol::{b64, cbor, origin};
use qxp_relay::push::{PushJob, vapid_header};
use qxp_relay::{DEFAULT_LIMITS, Relay, Throttle, router, system_clock};
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage:
  qxp-relay serve --db PATH --listen ADDR
      Serve plain HTTP on ADDR (e.g. 127.0.0.1:8080). Put a TLS proxy in front:
      clients only accept https:// origins. With QXP_PUSH_SUBJECT set to a
      contact for push services (https://<host> or mailto:...), it also
      sends Web Push wake-ups. QXP_MAX_TTL sets the relay's max_ttl (§2.1),
      how long it keeps packets added with a send token and blobs: a number
      with a unit, s, m, h or d (30s, 15m, 1h, 7d); default 7d, at most
      365d. Contact requests keep 7 days regardless (§3.4). QXP_MAX_BLOB
      sets its max_blob, the largest blob's ciphertext it accepts, in bytes
      (65536); default 67108864, at least 49168, so a group picture fits.
      QXP_NEW_USERS_PER_HOUR caps new mailboxes an hour (default 5) and
      QXP_MSGS_PER_MINUTE caps packets a minute from one send token
      (default 60); 0 turns either off. Both refuse with 429. The packet counts
      live in memory only: a restart forgets them. QXP_OPEN_INVITES=1
      (1 or 0) hands out invites to anyone who asks (POST /v0/invites,
      §2.1): they count against the hour's new mailboxes.
  qxp-relay provision --db PATH --origin ORIGIN
      Create a one-time provisioning invite and print the provisioning record
      as unpadded base64url of its CBOR. Needed only for the first member:
      every invitation a member makes also lets one new person join.
  qxp-relay mailboxes --db PATH
      List every mailbox: when it joined, whose invitation brought it in
      (\"operator\" for a provisioning record, \"open invite\" for one the
      relay minted), and whether it is banned.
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

/// Milliseconds from a duration: digits and a unit, `s`, `m`, `h` or `d`
/// (`30s`, `15m`, `1h`, `7d`). The unit is required.
fn parse_ttl(s: &str) -> Result<u64, String> {
    let bad = || format!("{s}: not a duration like 30s, 15m, 1h or 7d");
    let (digits, unit) = ["s", "m", "h", "d"].iter().find_map(|u| s.strip_suffix(u).map(|d| (d, *u))).ok_or_else(bad)?;
    let unit: u64 = match unit {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => 86_400_000,
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    digits.parse::<u64>().ok().and_then(|n| n.checked_mul(unit)).ok_or(format!("{s}: too large"))
}

/// A whole number: plain decimal digits (`120`).
fn parse_count(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// A count of bytes: plain decimal digits (`65536`).
fn parse_bytes(s: &str) -> Result<u64, String> {
    parse_count(s).ok_or_else(|| format!("{s}: not a byte count like 65536"))
}

/// The largest blob a relay must keep, its `max_blob`: a group picture's
/// ciphertext (§2.1, §5.3).
const MIN_BLOB: u64 = (qxp_protocol::bounds::AVATAR + qxp_protocol::blob::TAG) as u64;

/// The limits `serve` runs with, from `QXP_MAX_TTL` and `QXP_MAX_BLOB`:
/// unset keeps `DEFAULT_LIMITS`; a shorter `max_ttl` loses packets and
/// blobs a device did not read in time (§2.3, §2.4), and a smaller
/// `max_blob` refuses larger files (413). `max_packet` stays at its protocol
/// minimum, which every valid packet meets (§0.2, §2.1). Contact requests
/// keep `REQUEST_TTL` whatever this is (§3.4).
fn limits_from(max_ttl: Option<&str>, max_blob: Option<&str>) -> Result<Limits, String> {
    let mut limits = DEFAULT_LIMITS;
    if let Some(s) = max_ttl {
        let ms = parse_ttl(s).map_err(|e| format!("QXP_MAX_TTL: {e}"))?;
        if ms == 0 {
            return Err("QXP_MAX_TTL: must be more than 0s".into());
        }
        if ms > qxp_protocol::types::INACTIVE_MAX {
            return Err("QXP_MAX_TTL: at most 365d".into());
        }
        limits.max_ttl = ms;
    }
    if let Some(s) = max_blob {
        let n = parse_bytes(s).map_err(|e| format!("QXP_MAX_BLOB: {e}"))?;
        if n < MIN_BLOB {
            return Err(format!("QXP_MAX_BLOB: at least {MIN_BLOB}, so a group picture fits"));
        }
        if n > qxp_protocol::bounds::BLOB as u64 {
            return Err(format!("QXP_MAX_BLOB: at most {}", qxp_protocol::bounds::BLOB));
        }
        limits.max_blob = n;
    }
    Ok(limits)
}

/// A flag as the relay's environment reads it: unset or `0` is off, `1`
/// on, anything else an error.
fn flag_from(name: &str, v: Option<&str>) -> Result<bool, String> {
    match v {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(s) => Err(format!("{name}: {s}: must be 1 or 0")),
    }
}

/// An environment variable's value: absent and empty both mean unset.
fn env_value(name: &str) -> Result<Option<String>, String> {
    text_of(name, std::env::var_os(name))
}

fn text_of(name: &str, v: Option<std::ffi::OsString>) -> Result<Option<String>, String> {
    match v.as_deref().map(|v| v.to_str()) {
        None | Some(Some("")) => Ok(None),
        Some(Some(s)) => Ok(Some(s.to_owned())),
        Some(None) => Err(format!("{name}: not valid UTF-8")),
    }
}

fn limits_from_env() -> Result<Limits, String> {
    limits_from(env_value("QXP_MAX_TTL")?.as_deref(), env_value("QXP_MAX_BLOB")?.as_deref())
}

/// The rate limits `serve` runs with, from `QXP_NEW_USERS_PER_HOUR` and
/// `QXP_MSGS_PER_MINUTE` (§2.1, §2.3): unset keeps `Throttle::DEFAULT`, `0`
/// turns one off.
fn throttle_from(new_users: Option<&str>, msgs: Option<&str>) -> Result<Throttle, String> {
    let mut t = Throttle::DEFAULT;
    if let Some(s) = new_users {
        t.new_users_per_hour = parse_count(s).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| format!("QXP_NEW_USERS_PER_HOUR: {s}: not a count like 5"))?;
    }
    if let Some(s) = msgs {
        t.msgs_per_minute = parse_count(s).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| format!("QXP_MSGS_PER_MINUTE: {s}: not a count like 60"))?;
    }
    Ok(t)
}

fn throttle_from_env() -> Result<Throttle, String> {
    throttle_from(env_value("QXP_NEW_USERS_PER_HOUR")?.as_deref(), env_value("QXP_MSGS_PER_MINUTE")?.as_deref())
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
    let open = |limits: Limits| -> Result<Relay, String> {
        let conn = rusqlite::Connection::open(opt("--db")?).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(|e| e.to_string())?;
        // An operator command and serve wait for each other's write lock.
        conn.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
        Relay::open(conn, limits, system_clock()).map_err(|e| e.to_string())
    };
    match cmd.as_str() {
        "provision" => {
            let origin = opt("--origin")?;
            if !origin::is_valid_origin(origin) {
                return Err(format!("invalid relay origin: {origin}"));
            }
            let cap = random32()?;
            open(DEFAULT_LIMITS)?.add_invite(&cap).map_err(|e| format!("{e:?}"))?;
            println!("{}", b64::encode(&cbor::to_vec(&ProvisioningRecord::new(origin.into(), cap))));
            Ok(())
        }
        "mailboxes" => {
            for m in open(DEFAULT_LIMITS)?.members().map_err(|e| format!("{e:?}"))? {
                let joined = m.joined_at.map_or("joined before records".into(), |t| format!("joined {}", utc(t)));
                let by = match (m.joined_at, m.invited_by, m.minted) {
                    (_, Some(b), _) => format!("invited by {}", b64::encode(&b)),
                    (Some(_), None, true) => "invited by open invite".into(),
                    (Some(_), None, false) => "invited by operator".into(),
                    (None, None, _) => String::new(),
                };
                let banned = if m.banned { "  BANNED" } else { "" };
                println!("{}  {joined}  {by}{banned}", b64::encode(&m.mailbox));
            }
            Ok(())
        }
        "ban" => {
            let id = args.iter().skip(1).find(|a| !a.starts_with("--") && Some(a.as_str()) != opt("--db").ok());
            let id = id.and_then(|a| b64::decode32(a)).ok_or(format!("missing or invalid MAILBOX_ID\n{USAGE}"))?;
            if !open(DEFAULT_LIMITS)?.ban(&id).map_err(|e| format!("{e:?}"))? {
                return Err("no such mailbox".into());
            }
            println!("banned {}", b64::encode(&id));
            Ok(())
        }
        "serve" => {
            let listen = opt("--listen")?.to_owned();
            let limits = limits_from_env()?;
            let throttle = throttle_from_env()?;
            let open_invites = flag_from("QXP_OPEN_INVITES", env_value("QXP_OPEN_INVITES")?.as_deref())?;
            let mut relay = open(limits)?.with_throttle(throttle).with_open_invites(open_invites);
            eprintln!("qxp-relay keeps packets and blobs for {} ms, blobs up to {} bytes", limits.max_ttl, limits.max_blob);
            eprintln!(
                "qxp-relay throttle: {} new mailboxes an hour, {} packets a minute per send token (0: off)",
                throttle.new_users_per_hour, throttle.msgs_per_minute
            );
            if open_invites {
                eprintln!("qxp-relay hands out invites to anyone: POST /v0/invites");
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ttl_is_digits_and_a_unit() {
        assert_eq!(parse_ttl("30s"), Ok(30_000));
        assert_eq!(parse_ttl("15m"), Ok(900_000));
        assert_eq!(parse_ttl("1h"), Ok(3_600_000));
        assert_eq!(parse_ttl("7d"), Ok(604_800_000));
        for bad in ["", "60", "1w", "d", "h1", "1.5h", "-5m", " 1h", "1h ", "1é", "é", "1💥", "99999999999999999999d"] {
            assert!(parse_ttl(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_byte_count_is_plain_digits() {
        assert_eq!(parse_bytes("65536"), Ok(65_536));
        assert_eq!(parse_bytes("0"), Ok(0));
        for bad in ["", "64M", "64 MiB", "-1", " 1", "1 ", "0x10", "1.5", "é", "99999999999999999999"] {
            assert!(parse_bytes(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_rate_limits_are_the_defaults_unless_set() {
        assert_eq!(throttle_from(None, None), Ok(Throttle::DEFAULT));
        assert_eq!(throttle_from(Some("2"), None), Ok(Throttle { new_users_per_hour: 2, ..Throttle::DEFAULT }));
        assert_eq!(throttle_from(None, Some("0")), Ok(Throttle { msgs_per_minute: 0, ..Throttle::DEFAULT }));
        assert_eq!(throttle_from(Some("0"), Some("30")), Ok(Throttle { new_users_per_hour: 0, msgs_per_minute: 30 }));
        assert_eq!(throttle_from(Some("4294967295"), None).map(|t| t.new_users_per_hour), Ok(u32::MAX));
        for bad in ["", "5k", "-1", " 5", "1.5", "4294967296", "99999999999999999999"] {
            assert!(throttle_from(Some(bad), None).is_err(), "{bad:?}");
            assert!(throttle_from(None, Some(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_limits_are_the_defaults_unless_set() {
        assert_eq!(limits_from(None, None), Ok(DEFAULT_LIMITS));
        assert_eq!(limits_from(Some("1h"), None), Ok(Limits { max_ttl: 3_600_000, ..DEFAULT_LIMITS }));
        assert_eq!(limits_from(Some("365d"), None), Ok(Limits { max_ttl: 365 * 86_400_000, ..DEFAULT_LIMITS }));
        assert_eq!(limits_from(None, Some("49168")), Ok(Limits { max_blob: 49_168, ..DEFAULT_LIMITS }));
        assert_eq!(limits_from(Some("1h"), Some("1048576")), Ok(Limits { max_ttl: 3_600_000, max_blob: 1_048_576, max_packet: 66_560 }));
        for bad in ["0s", "60", "", "366d", "18446744073709551s", "99999999999999999999d"] {
            assert!(limits_from(Some(bad), None).is_err(), "{bad:?}");
        }
        for bad in ["", "0", "49167", "67108865", "64M", "1e6"] {
            assert!(limits_from(None, Some(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_open_invites_flag_is_1_or_0() {
        assert_eq!(flag_from("QXP_OPEN_INVITES", None), Ok(false));
        assert_eq!(flag_from("QXP_OPEN_INVITES", Some("0")), Ok(false));
        assert_eq!(flag_from("QXP_OPEN_INVITES", Some("1")), Ok(true));
        // Not "anything non-empty": a 0-like spelling must not turn it on.
        for bad in ["false", "no", "2", " 1", "1 ", "yes", "1\n"] {
            assert!(flag_from("QXP_OPEN_INVITES", Some(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_empty_or_undecodable_env_value() {
        // Empty is how the line looks once cleared; it means the default.
        assert_eq!(text_of("QXP_MAX_TTL", None), Ok(None));
        assert_eq!(text_of("QXP_MAX_TTL", Some("".into())), Ok(None));
        assert_eq!(text_of("QXP_MAX_TTL", Some("1h".into())), Ok(Some("1h".into())));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            assert!(text_of("QXP_MAX_TTL", Some(std::ffi::OsString::from_vec(vec![b'1', b'h', 0xff]))).is_err());
        }
    }
}
