//! The TOKSIM wire protocol: framing, messages, version negotiation and
//! authentication. Pure functions over bytes, so it can be fuzzed.
//!
//! # Framing
//! One byte kind, four bytes big-endian length, payload. Each direction and
//! kind has a size limit; a larger frame closes the connection.
//!
//! | kind | direction | payload | limit |
//! |------|-----------|---------|-------|
//! | 0 | both | JSON [`ClientMsg`] / [`ServerMsg`] | 64 KiB from clients, 1 MiB from the server |
//! | 1 | server | site state (JSON) | 64 MiB |
//! | 2 | server | historian (1 byte facility + binary trend) | 64 MiB |
//!
//! # Handshake
//! 1. The server sends [`ServerMsg::Challenge`] with a random nonce and the
//!    protocol versions it speaks.
//! 2. The client answers [`ClientMsg::Hello`] with the versions it speaks and
//!    `proof` = HMAC-SHA256(key = session password, nonce || name), hex. The
//!    password itself never crosses the network.
//! 3. The server checks the proof in constant time and answers
//!    [`ServerMsg::Welcome`] or [`ServerMsg::Refused`].
//!
//! Traffic is not encrypted: the protocol is for a local network; use a VPN or
//! an SSH tunnel across the internet.
use std::io::{Read, Write};

use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use toksim_core::engine::info::Role;
use toksim_core::site::{Desk, SiteCommand};

use crate::app::sim::{SimControl, SimCtrl};

/// Oldest protocol version this build speaks.
pub const PROTOCOL_MIN: u32 = 2;
/// Newest protocol version this build speaks.
pub const PROTOCOL_MAX: u32 = 2;

/// Frame kinds.
pub mod kind {
    /// A JSON message.
    pub const JSON: u8 = 0;
    /// Site state.
    pub const STATE: u8 = 1;
    /// Historian record.
    pub const HISTORY: u8 = 2;
}

/// Largest frame a client may send [bytes].
pub const MAX_CLIENT_FRAME: usize = 64 << 10;
/// Largest JSON message the server sends [bytes].
pub const MAX_SERVER_JSON: usize = 1 << 20;
/// Largest state or historian frame the server sends [bytes].
pub const MAX_SERVER_FRAME: usize = 64 << 20;
/// Longest chat or note text accepted from a client [characters].
pub const MAX_TEXT: usize = 500;

/// A participant as the roster shows it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Peer {
    /// Session id.
    pub id: u64,
    /// Display name.
    pub name: String,
    /// Role.
    pub role: Role,
    /// Desk.
    pub desk: Desk,
    /// Network address (or "local" for the host).
    pub addr: String,
    /// Whether this is the hosting workstation.
    pub host: bool,
    /// Team.
    #[serde(default)]
    pub team: String,
}

/// Messages from a client.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ClientMsg {
    /// Answer to the challenge: who joins and the password proof.
    Hello {
        /// Display name.
        name: String,
        /// Role.
        role: Role,
        /// Desk.
        desk: Desk,
        /// Team.
        #[serde(default)]
        team: String,
        /// HMAC-SHA256(password, nonce || name), hex.
        proof: String,
        /// Oldest protocol version the client speaks.
        protocol_min: u32,
        /// Newest protocol version the client speaks.
        protocol_max: u32,
        /// TOKSIM version, for the server log.
        version: String,
        /// Session id to resume after a reconnect.
        #[serde(default)]
        resume: Option<u64>,
    },
    /// A site command, numbered by the client.
    Cmd {
        /// Client's number for the reply.
        id: u64,
        /// The command.
        cmd: SiteCommand,
    },
    /// A simulator control (instructor only).
    Sim {
        /// Client's number for the reply.
        id: u64,
        /// The control.
        ctl: SimControl,
    },
    /// Keep-alive when there is nothing else to send.
    Ping,
    /// Leaving.
    Bye,
}

/// Messages from the server.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ServerMsg {
    /// First message on a connection.
    Challenge {
        /// Random nonce, hex.
        nonce: String,
        /// Oldest protocol version the server speaks.
        protocol_min: u32,
        /// Newest protocol version the server speaks.
        protocol_max: u32,
        /// TOKSIM version of the server.
        version: String,
    },
    /// Accepted.
    Welcome {
        /// Session id.
        id: u64,
        /// Name of the site's tokamak configuration.
        site: String,
        /// TOKSIM version of the server.
        version: String,
        /// Protocol version both sides use.
        protocol: u32,
    },
    /// Refused, with the reason; the server closes the connection.
    Refused(String),
    /// Reply to a command.
    Result {
        /// The client's number of the command.
        id: u64,
        /// Whether it was executed.
        ok: bool,
        /// Confirmation or reason.
        text: String,
    },
    /// Who is connected.
    Roster(Vec<Peer>),
    /// Simulator status.
    Sim(SimCtrl),
}

/// A protocol violation or transport failure.
#[derive(Debug, thiserror::Error)]
pub enum ProtoError {
    /// The connection failed.
    #[error("connection: {0}")]
    Io(#[from] std::io::Error),
    /// A frame larger than allowed for its kind.
    #[error("frame of {size} bytes exceeds the {limit} byte limit")]
    TooLarge {
        /// Announced size.
        size: usize,
        /// Limit for this frame.
        limit: usize,
    },
    /// A frame that is not valid JSON for the expected message.
    #[error("malformed message: {0}")]
    Malformed(#[from] serde_json::Error),
}

/// Write one frame.
pub fn write_frame(w: &mut impl Write, kind: u8, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| std::io::Error::other("frame too large"))?;
    w.write_all(&[kind])?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

/// Read one frame, refusing any larger than `limit(kind)` before allocating it.
pub fn read_frame(r: &mut impl Read, limit: impl Fn(u8) -> usize) -> Result<(u8, Vec<u8>), ProtoError> {
    let mut h = [0u8; 5];
    r.read_exact(&mut h)?;
    let size = u32::from_be_bytes([h[1], h[2], h[3], h[4]]) as usize;
    let max = limit(h[0]);
    if size > max {
        return Err(ProtoError::TooLarge { size, limit: max });
    }
    let mut b = vec![0u8; size];
    r.read_exact(&mut b)?;
    Ok((h[0], b))
}

/// Frame limits for what a server accepts from a client.
pub fn client_limit(kind: u8) -> usize {
    if kind == kind::JSON { MAX_CLIENT_FRAME } else { 0 }
}

/// Frame limits for what a client accepts from a server.
pub fn server_limit(kind: u8) -> usize {
    match kind {
        kind::JSON => MAX_SERVER_JSON,
        kind::STATE | kind::HISTORY => MAX_SERVER_FRAME,
        _ => 0,
    }
}

/// Send a JSON message.
pub fn send_json<T: Serialize>(w: &mut impl Write, m: &T) -> std::io::Result<()> {
    write_frame(w, kind::JSON, &serde_json::to_vec(m).map_err(std::io::Error::other)?)
}

/// Decode a client message.
pub fn decode_client(b: &[u8]) -> Result<ClientMsg, ProtoError> {
    Ok(serde_json::from_slice(b)?)
}

/// Decode a server message.
pub fn decode_server(b: &[u8]) -> Result<ServerMsg, ProtoError> {
    Ok(serde_json::from_slice(b)?)
}

/// The protocol version both sides speak, if any.
pub fn negotiate(their_min: u32, their_max: u32) -> Option<u32> {
    let hi = their_max.min(PROTOCOL_MAX);
    (hi >= their_min.max(PROTOCOL_MIN)).then_some(hi)
}

fn hex(b: &[u8]) -> String {
    const H: &[u8; 16] = b"0123456789abcdef";
    b.iter().flat_map(|x| [char::from(H[usize::from(x >> 4)]), char::from(H[usize::from(x & 15)])]).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || s.len() > 128 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// A fresh random nonce, hex.
pub fn nonce() -> String {
    let mut b = [0u8; 32];
    if getrandom::fill(&mut b).is_err() {
        // no OS randomness: fall back to the clock (still unique per connection)
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        b[..16].copy_from_slice(&t.to_le_bytes());
    }
    hex(&b)
}

fn mac(password: &str, nonce: &str, name: &str) -> Option<Hmac<Sha256>> {
    // HMAC takes keys of any length, so this is always Some
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(password.as_bytes()).ok()?;
    m.update(nonce.as_bytes());
    m.update(&[0]);
    m.update(name.as_bytes());
    Some(m)
}

/// The client's proof of the password for this nonce and name, hex.
pub fn proof(password: &str, nonce: &str, name: &str) -> String {
    mac(password, nonce, name).map(|m| hex(&m.finalize().into_bytes())).unwrap_or_default()
}

/// Check a proof in constant time. An empty session password admits anyone.
pub fn verify(password: &str, nonce: &str, name: &str, proof_hex: &str) -> bool {
    if password.is_empty() {
        return true;
    }
    let (Some(p), Some(m)) = (unhex(proof_hex), mac(password, nonce, name)) else { return false };
    m.verify_slice(&p).is_ok()
}

/// Token bucket: `rate` events per second, bursts up to `burst`.
#[derive(Debug, Clone)]
pub struct RateLimit {
    rate: f64,
    burst: f64,
    tokens: f64,
    last: f64,
}

impl RateLimit {
    /// A full bucket.
    pub fn new(rate: f64, burst: f64) -> Self {
        RateLimit { rate, burst, tokens: burst, last: 0.0 }
    }

    /// Whether an event at time `now` [s] is allowed; spends a token if so.
    pub fn allow(&mut self, now: f64) -> bool {
        self.tokens = (self.tokens + (now - self.last).max(0.0) * self.rate).min(self.burst);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Clean a display name or team from a client: no control characters, bounded.
pub fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

/// Whether a command's free text is within limits.
pub fn command_ok(cmd: &SiteCommand) -> bool {
    match cmd {
        SiteCommand::Chat { text, .. } => text.chars().count() <= MAX_TEXT,
        _ => serde_json::to_vec(cmd).is_ok_and(|b| b.len() <= MAX_CLIENT_FRAME),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn proof_verifies_only_with_the_right_password() {
        let n = nonce();
        assert_eq!(n.len(), 64);
        let p = proof("secret", &n, "alice");
        assert!(verify("secret", &n, "alice", &p));
        assert!(!verify("wrong", &n, "alice", &p));
        assert!(!verify("secret", &n, "mallory", &p));
        assert!(!verify("secret", &nonce(), "alice", &p));
        assert!(!verify("secret", &n, "alice", "zz"));
        assert!(verify("", &n, "anyone", ""));
    }

    #[test]
    fn versions_negotiate_to_the_newest_shared() {
        assert_eq!(negotiate(PROTOCOL_MIN, PROTOCOL_MAX), Some(PROTOCOL_MAX));
        assert_eq!(negotiate(1, 1), None);
        assert_eq!(negotiate(PROTOCOL_MAX + 1, PROTOCOL_MAX + 5), None);
    }

    #[test]
    fn rate_limit_allows_bursts_then_the_rate() {
        let mut r = RateLimit::new(10.0, 5.0);
        assert_eq!((0..10).filter(|_| r.allow(0.0)).count(), 5);
        assert!(r.allow(0.1));
        assert!(!r.allow(0.1));
        assert_eq!((0..40).filter(|i| r.allow(1.0 + f64::from(*i) * 0.01)).count(), 8);
    }

    #[test]
    fn oversized_frames_are_refused_before_allocation() {
        let mut b = vec![kind::JSON];
        b.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(matches!(read_frame(&mut b.as_slice(), client_limit), Err(ProtoError::TooLarge { .. })));
        let mut b = vec![kind::STATE, 0, 0, 0, 1, 0];
        assert!(matches!(read_frame(&mut b.as_slice(), client_limit), Err(ProtoError::TooLarge { .. })));
        let _ = &mut b;
    }

    #[test]
    fn messages_round_trip() {
        let m = ClientMsg::Hello {
            name: "a".into(),
            role: Role::Operator,
            desk: Desk::Smr,
            team: String::new(),
            proof: proof("pw", "n", "a"),
            protocol_min: PROTOCOL_MIN,
            protocol_max: PROTOCOL_MAX,
            version: "x".into(),
            resume: Some(3),
        };
        let mut w = Vec::new();
        send_json(&mut w, &m).unwrap();
        let (k, b) = read_frame(&mut w.as_slice(), client_limit).unwrap();
        assert_eq!(k, kind::JSON);
        assert_eq!(decode_client(&b).unwrap(), m);
    }

    proptest! {
        #[test]
        fn decoders_never_panic(b in prop::collection::vec(any::<u8>(), 0..2048)) {
            let _ = decode_client(&b);
            let _ = decode_server(&b);
            let _ = read_frame(&mut b.as_slice(), client_limit);
            let _ = read_frame(&mut b.as_slice(), server_limit);
        }

        #[test]
        fn proofs_never_panic(pw in "\\PC{0,40}", n in "\\PC{0,80}", name in "\\PC{0,30}", p in "\\PC{0,140}") {
            let _ = verify(&pw, &n, &name, &p);
        }
    }
}
