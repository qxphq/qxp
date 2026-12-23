//! Push (§6): the relay's notifications to devices. `set_push` keeps each
//! device's endpoint, `push_mailbox` queues one `PushJob` per device that is
//! due, and `main.rs`'s `push_worker` sends it. Invariants: only known push
//! services (`is_push_endpoint`), at most one push per device per
//! `PUSH_EVERY_MS`, and none while any device of the mailbox has a read open
//! or just ended one (`is_open`). The `push` table in `lib.rs`'s `SCHEMA`
//! holds the registrations and the last push time.

use crate::{Fail, R, Relay};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use qxp_protocol::b64;
use qxp_protocol::relay::{Capability, MailboxId};
use qxp_protocol::types::{PushKey, PushRegistration};
use rusqlite::{Connection, params};
use tokio::sync::mpsc;

/// A device with a read in progress, or that ended one within this long, is
/// open (§6): its mailbox gets no pushes. Covers the moment between long polls.
pub const PUSH_GRACE_MS: u64 = 5_000;
/// At most one push per device this often.
pub const PUSH_EVERY_MS: u64 = 30_000;
/// Push services the relay sends to (§6); others are refused.
const PUSH_HOSTS: [&str; 4] = ["fcm.googleapis.com", ".push.services.mozilla.com", ".push.apple.com", ".notify.windows.com"];

/// A push to send: the device, and its endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushJob {
    pub mailbox: MailboxId,
    pub device_id: [u8; 32],
    pub endpoint: String,
}

pub(crate) struct Push {
    key: SigningKey,
    jobs: mpsc::UnboundedSender<PushJob>,
}

/// Whether the relay sends pushes to `endpoint`: https at a known push
/// service, so the relay cannot be made to call anything else.
pub fn is_push_endpoint(endpoint: &str) -> bool {
    let Some(rest) = endpoint.strip_prefix("https://") else { return false };
    let host = rest.split('/').next().expect("split yields one");
    // The 1024-byte cap keeps the stored endpoint, and the JWT it is sent
    // in, small; `@` and `:` could smuggle in a user part or another port.
    endpoint.len() <= 1024 && !host.contains(['@', ':']) && PUSH_HOSTS.iter().any(|h| if h.starts_with('.') { host.ends_with(h) } else { host == *h })
}

/// The `Authorization` header of a Web Push (RFC 8292): a JWT for the
/// endpoint's origin, valid 12 hours, signed with the relay's key.
pub fn vapid_header(key: &SigningKey, subject: &str, endpoint: &str, now_ms: u64) -> String {
    let rest = endpoint.strip_prefix("https://").expect("push endpoints are https");
    let aud = format!("https://{}", rest.split('/').next().expect("split yields one"));
    let header = b64::encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = b64::encode(format!(r#"{{"aud":"{aud}","exp":{},"sub":"{subject}"}}"#, now_ms / 1000 + 12 * 3600).as_bytes());
    let unsigned = format!("{header}.{claims}");
    let sig: Signature = key.sign(unsigned.as_bytes());
    let public = key.verifying_key().to_encoded_point(false);
    format!("vapid t={unsigned}.{}, k={}", b64::encode(&sig.to_bytes()), b64::encode(public.as_bytes()))
}

impl Relay {
    /// Turns on pushes (§6), with the VAPID key kept in the database (made
    /// from `random` the first time). The caller sends the returned jobs.
    pub fn enable_push(&mut self, random: [u8; 32]) -> rusqlite::Result<mpsc::UnboundedReceiver<PushJob>> {
        let db = self.db.get_mut().unwrap_or_else(|e| e.into_inner());
        db.execute("INSERT OR IGNORE INTO settings (name, value) VALUES ('vapid_key', ?1)", [&random[..]])?;
        let secret: Vec<u8> = db.query_row("SELECT value FROM settings WHERE name = 'vapid_key'", [], |r| r.get(0))?;
        let key = SigningKey::from_slice(&secret).expect("a valid P-256 key");
        let (jobs, rx) = mpsc::unbounded_channel();
        self.push = Some(Push { key, jobs });
        Ok(rx)
    }

    /// The VAPID signing key, if pushes are on.
    pub fn push_signing_key(&self) -> Option<&SigningKey> {
        self.push.as_ref().map(|p| &p.key)
    }

    /// `GET /v0/push-key` (§6).
    pub fn push_key(&self) -> R<PushKey> {
        let p = self.push.as_ref().ok_or(Fail::NotFound)?;
        Ok(PushKey { key: p.key.verifying_key().to_encoded_point(false).as_bytes().to_vec() })
    }

    /// `PUT .../push` (§6).
    pub fn set_push(&self, mailbox: &MailboxId, owner_cap: &Capability, reg: &PushRegistration) -> R<()> {
        if self.push.is_none() {
            return Err(Fail::NotFound);
        }
        let db = self.db();
        self.check_owner(&db, mailbox, owner_cap)?;
        match (&reg.provider, &reg.token) {
            // Both fields absent unregisters this device's subscription (§6).
            (None, None) => {
                db.execute("DELETE FROM push WHERE mailbox = ?1 AND device_id = ?2", params![mailbox, reg.device_id])?;
            }
            // §6: the registration's `token` field is the endpoint URL.
            (Some(p), Some(endpoint)) if p == "webpush" && is_push_endpoint(endpoint) => {
                db.execute(
                    "INSERT INTO push (mailbox, device_id, endpoint) VALUES (?1, ?2, ?3)
                     ON CONFLICT (mailbox, device_id) DO UPDATE SET endpoint = ?3",
                    params![mailbox, reg.device_id, endpoint],
                )?;
            }
            _ => return Err(Fail::BadRequest),
        }
        Ok(())
    }

    /// Forgets a device whose push service said it is gone.
    pub fn drop_push(&self, job: &PushJob) -> R<()> {
        self.db().execute("DELETE FROM push WHERE mailbox = ?1 AND device_id = ?2 AND endpoint = ?3", params![job.mailbox, job.device_id, job.endpoint])?;
        Ok(())
    }

    /// Queues a push to each registered device of `mailbox` that was not
    /// pushed recently, unless one of its devices is open.
    pub(crate) fn push_mailbox(&self, db: &Connection, mailbox: &MailboxId) -> R<()> {
        let Some(push) = &self.push else { return Ok(()) };
        let now = (self.clock)();
        if self.is_open(mailbox, now) {
            return Ok(());
        }
        let due: Vec<(Vec<u8>, String)> = db
            .prepare_cached("SELECT device_id, endpoint FROM push WHERE mailbox = ?1 AND last_push <= ?2")?
            .query_map(params![mailbox, now.saturating_sub(PUSH_EVERY_MS)], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, endpoint) in due {
            let device_id: [u8; 32] = id.try_into().expect("push device IDs are 32 bytes");
            db.prepare_cached("UPDATE push SET last_push = ?3 WHERE mailbox = ?1 AND device_id = ?2")?.execute(params![mailbox, device_id, now])?;
            let _ = push.jobs.send(PushJob { mailbox: *mailbox, device_id, endpoint });
        }
        Ok(())
    }

    /// Whether a device of `mailbox` is open: a read in progress, or one
    /// just ended (§6). Forgets devices of any mailbox that are not.
    fn is_open(&self, mailbox: &MailboxId, now: u64) -> bool {
        let mut reading = self.reading.lock().unwrap();
        reading.retain(|_, r| r.open > 0 || now.saturating_sub(r.ended) < PUSH_GRACE_MS);
        reading.keys().any(|(m, _)| m == mailbox)
    }
}
