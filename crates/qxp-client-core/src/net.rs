//! Outgoing relay requests. The core queues `Request`s; the adapter sends the
//! HTTP form of each lane's head and reports the status back.

use crate::RefusedKind;
use qxp_protocol::relay::RelayCredentials;
use qxp_protocol::types::{
    CreateMailbox, Destination, ExpiryRequest, InviteBody, PushRegistration, ReleaseRequest, SendTokenBody, SubmitPacket, SubmitRequest,
};
use qxp_protocol::{VERSION, b64, cbor, relay::cap_hash};
use serde::{Deserialize, Serialize};

/// Senders cannot see the recipient's limits, so they use 7 days (§2.3).
pub const PACKET_TTL: u64 = 7 * qxp_protocol::types::DAY_MS;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Op {
    CreateMailbox {
        #[serde(with = "serde_bytes")]
        invite_cap: [u8; 32],
    },
    Register {
        #[serde(with = "serde_bytes")]
        token: [u8; 32],
    },
    Revoke {
        #[serde(with = "serde_bytes")]
        token: [u8; 32],
    },
    /// Lets one new profile create a mailbox here (§2.1).
    AddInvite {
        #[serde(with = "serde_bytes")]
        cap_hash: [u8; 32],
    },
    Submit {
        #[serde(with = "serde_bytes")]
        token: [u8; 32],
        #[serde(with = "serde_bytes")]
        packet: Vec<u8>,
        /// Not worth a push (§6).
        #[serde(default)]
        quiet: bool,
        /// A shorter life than `PACKET_TTL`, for `typing` and `presence` (§5.4).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ttl: Option<u64>,
    },
    /// A contact request: no capability (§3.4).
    SubmitRequest {
        #[serde(with = "serde_bytes")]
        packet: Vec<u8>,
    },
    /// Frees a contact request's place in this profile's inbox (§3.4).
    ReleaseRequest { position: u64 },
    /// Registers this device for pushes at `endpoint`, or with none,
    /// removes it (§6).
    SetPush {
        #[serde(with = "serde_bytes")]
        device_id: [u8; 32],
        endpoint: Option<String>,
    },
    /// Asks how long the mailbox may go unused, and when it was last used
    /// (§2.5).
    GetExpiry,
    /// Sets how long the mailbox may go unused (§2.5).
    SetExpiry { inactive_after: u64 },
}

/// What happens after a request succeeds.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Followup {
    /// Queue more requests (used when order across mailboxes matters).
    Enqueue(Vec<Request>),
    /// The invitation's secret (the capability of §3.1): registered and
    /// synced, so it may be shown.
    InviteReady([u8; 32]),
    /// The new relay's mailbox and tokens are set up; switch to it (§3.3).
    SwitchRelay(String),
}

/// Requests to the same mailbox (a lane) run in order; lanes are independent.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub dest: Destination,
    pub op: Op,
    pub then: Vec<Followup>,
    /// What a refusal means, for clients to choose a message.
    #[serde(default)]
    pub kind: RefusedKind,
}

impl Request {
    pub fn new(dest: Destination, op: Op) -> Self {
        Request { id: 0, dest, op, then: vec![], kind: RefusedKind::Mailbox }
    }

    /// Marks what this request belongs to.
    pub fn tagged(mut self, kind: RefusedKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn then(mut self, f: Followup) -> Self {
        self.then.push(f);
        self
    }

    pub fn then_enqueue(self, reqs: Vec<Request>) -> Self {
        if reqs.is_empty() { self } else { self.then(Followup::Enqueue(reqs)) }
    }
}

/// An HTTP request for the adapter to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: &'static str,
    pub url: String,
    /// Full `Authorization` header value, when one is sent.
    pub authorization: Option<String>,
    /// `application/cbor` body, if any.
    pub body: Option<Vec<u8>>,
}

fn auth(cap: &[u8; 32]) -> String {
    format!("qxp {}", b64::encode(cap))
}

fn mailbox_url(dest: &Destination, tail: &str) -> String {
    format!("{}/v{VERSION}/mailboxes/{}{tail}", dest.url, b64::encode(&dest.mailbox_id))
}

pub(crate) fn http(seed: &[u8; 16], req: &Request) -> HttpRequest {
    let owner = || RelayCredentials::derive(seed, &req.dest.url).expect("queued origins are valid").owner_cap;
    let token_body = |t: &[u8; 32]| Some(cbor::to_vec(&SendTokenBody { send_token: *t }));
    match &req.op {
        Op::CreateMailbox { invite_cap } => HttpRequest {
            method: "POST",
            url: format!("{}/v{VERSION}/mailboxes", req.dest.url),
            authorization: Some(auth(invite_cap)),
            body: Some(cbor::to_vec(&CreateMailbox { mailbox_id: req.dest.mailbox_id, owner_cap_hash: cap_hash(&owner()) })),
        },
        Op::Register { token } => {
            HttpRequest { method: "POST", url: mailbox_url(&req.dest, "/send-tokens"), authorization: Some(auth(&owner())), body: token_body(token) }
        }
        Op::Revoke { token } => {
            HttpRequest { method: "POST", url: mailbox_url(&req.dest, "/send-tokens/revoke"), authorization: Some(auth(&owner())), body: token_body(token) }
        }
        Op::AddInvite { cap_hash } => HttpRequest {
            method: "POST",
            url: mailbox_url(&req.dest, "/invites"),
            authorization: Some(auth(&owner())),
            body: Some(cbor::to_vec(&InviteBody { invite_cap_hash: *cap_hash })),
        },
        Op::Submit { token, packet, quiet, ttl } => HttpRequest {
            method: "POST",
            url: mailbox_url(&req.dest, "/packets"),
            authorization: Some(auth(token)),
            body: Some(cbor::to_vec(&SubmitPacket { ttl: ttl.unwrap_or(PACKET_TTL), quiet: *quiet, packet: packet.clone() })),
        },
        Op::SubmitRequest { packet } => HttpRequest {
            method: "POST",
            url: mailbox_url(&req.dest, "/requests"),
            authorization: None,
            body: Some(cbor::to_vec(&SubmitRequest { packet: packet.clone() })),
        },
        Op::ReleaseRequest { position } => HttpRequest {
            method: "POST",
            url: mailbox_url(&req.dest, "/requests/release"),
            authorization: Some(auth(&owner())),
            body: Some(cbor::to_vec(&ReleaseRequest { position: *position })),
        },
        Op::SetPush { device_id, endpoint } => HttpRequest {
            method: "PUT",
            url: mailbox_url(&req.dest, "/push"),
            authorization: Some(auth(&owner())),
            body: Some(cbor::to_vec(&PushRegistration {
                token: endpoint.clone(),
                provider: endpoint.as_ref().map(|_| "webpush".into()),
                device_id: *device_id,
            })),
        },
        Op::GetExpiry => HttpRequest { method: "GET", url: mailbox_url(&req.dest, "/expiry"), authorization: Some(auth(&owner())), body: None },
        Op::SetExpiry { inactive_after } => HttpRequest {
            method: "PUT",
            url: mailbox_url(&req.dest, "/expiry"),
            authorization: Some(auth(&owner())),
            body: Some(cbor::to_vec(&ExpiryRequest { inactive_after: *inactive_after })),
        },
    }
}

/// `PUT .../blobs/{blob_id}` on `dest` (§2.4). The adapter sends the
/// ciphertext as the body, as `application/octet-stream`.
pub(crate) fn blob_put(seed: &[u8; 16], dest: &Destination, id: &[u8; 32]) -> HttpRequest {
    let owner = RelayCredentials::derive(seed, &dest.url).expect("valid origin").owner_cap;
    HttpRequest { method: "PUT", url: mailbox_url(dest, &format!("/blobs/{}", b64::encode(id))), authorization: Some(auth(&owner)), body: None }
}

/// Where to fetch a file's blob (§2.4); no capability.
pub fn blob_url(file: &qxp_protocol::types::FileRef) -> String {
    format!("{}/v{VERSION}/blobs/{}", file.url, b64::encode(&file.id))
}

/// `device`: this device's push ID, so the relay pushes no device of the
/// mailbox while it reads (§2.3, §6).
pub(crate) fn read(seed: &[u8; 16], dest: &Destination, after: u64, wait: u64, device: Option<&[u8; 32]>) -> HttpRequest {
    let owner = RelayCredentials::derive(seed, &dest.url).expect("valid origin").owner_cap;
    let device = device.map(|d| format!("&device={}", b64::encode(d))).unwrap_or_default();
    HttpRequest { method: "GET", url: mailbox_url(dest, &format!("/packets?after={after}&wait={wait}{device}")), authorization: Some(auth(&owner)), body: None }
}

/// How the adapter's attempt ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 2xx with its body.
    Ok(Vec<u8>),
    /// 5xx, 429 (a rate limit of the relay's, §2.1, §2.3), or a network
    /// failure: send again later.
    Retry,
    /// Any other status: dropped, with its follow-ups.
    Rejected(u16, Vec<u8>),
}

impl Outcome {
    pub fn from_status(status: u16, body: Vec<u8>) -> Self {
        match status {
            200..=299 => Outcome::Ok(body),
            429 | 500..=599 => Outcome::Retry,
            s => Outcome::Rejected(s, body),
        }
    }
}
