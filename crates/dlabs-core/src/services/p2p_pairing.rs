//! Live pairing sessions (6-digit PIN + ephemeral QR), held in memory with a TTL like the cache they replace.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock, RwLockWriteGuard};

use rand::Rng;
use serde::{Deserialize, Serialize};

use super::p2p_service::P2pService;

pub const SESSION_TTL_SECONDS: i64 = 300;
pub const MAX_ATTEMPTS: u32 = 5;

const DEFAULT_CLIENT_NAME: &str = "Other Device";
const FALLBACK_HOST_NAME: &str = "DLabs Node";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PairingStatus {
    Pending,
    Requested,
    Approved,
    Rejected,
}

impl PairingStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Requested => "requested",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingHost {
    pub endpoint_id: String,
    pub name: String,
    pub ca_pubkey: Option<String>,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingClient {
    pub endpoint_id: String,
    pub name: String,
    pub ca_pubkey: Option<String>,
    pub joined_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingSession {
    pub token: String,
    pub pin: String,
    pub qr_nonce: String,
    pub status: PairingStatus,
    pub host: PairingHost,
    pub client: Option<PairingClient>,
    pub attempts_left: u32,
    pub created_at: i64,
    pub expires_at: i64,
}

/// Response of `create_session`: what the host shows (PIN + QR payload).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairingCreated {
    pub token: String,
    pub pin: String,
    pub qr_payload: String,
    pub expires_in: i64,
    pub host: PairingHost,
}

#[derive(Debug, Clone, Default)]
pub struct PairingJoinRequest {
    pub endpoint_id: String,
    pub name: Option<String>,
    pub ca_pubkey: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingError {
    /// Unknown/expired session or malformed client input.
    Invalid(String),
    /// The session exists but cannot take this transition (wrong status or locked out).
    Conflict(String),
}

impl std::fmt::Display for PairingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(msg) | Self::Conflict(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for PairingError {}

#[derive(Debug, Default)]
struct Sessions {
    by_token: HashMap<String, PairingSession>,
    by_pin: HashMap<String, String>,
}

impl Sessions {
    fn purge_expired(&mut self, now: i64) {
        let expired: Vec<String> = self
            .by_token
            .values()
            .filter(|s| now > s.expires_at)
            .map(|s| s.token.clone())
            .collect();
        for token in expired {
            self.remove(&token);
        }
    }

    fn remove(&mut self, token: &str) {
        if let Some(session) = self.by_token.remove(token) {
            self.by_pin.remove(&session.pin);
        }
    }
}

#[derive(Debug, Clone)]
pub struct P2pPairingService {
    p2p: Arc<P2pService>,
    sessions: Arc<RwLock<Sessions>>,
}

impl P2pPairingService {
    pub fn new(p2p: Arc<P2pService>) -> Self {
        Self {
            p2p,
            sessions: Arc::new(RwLock::new(Sessions::default())),
        }
    }

    /// Host identity when no native node is running: the facade endpoint id, or zeros when unknown.
    pub fn facade_host(&self, label: Option<String>) -> PairingHost {
        let endpoint_id = self.p2p.endpoint_id();
        PairingHost {
            endpoint_id: if endpoint_id.is_empty() { "0".repeat(64) } else { endpoint_id },
            name: FALLBACK_HOST_NAME.to_string(),
            ca_pubkey: None,
            label,
        }
    }

    fn write(&self) -> RwLockWriteGuard<'_, Sessions> {
        self.sessions.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// `qr_nonce` = None when the node could not issue one; a random local nonce is used instead.
    pub fn create_session(&self, host: PairingHost, qr_nonce: Option<String>) -> PairingCreated {
        let now = now_ts();
        let token = uuid::Uuid::new_v4().to_string();
        let qr_nonce = qr_nonce.filter(|n| !n.is_empty()).unwrap_or_else(random_nonce);

        let mut sessions = self.write();
        sessions.purge_expired(now);
        let pin = loop {
            let pin = random_pin();
            if !sessions.by_pin.contains_key(&pin) {
                break pin;
            }
        };
        let qr_payload = format!(
            "dlabsos://pair?token={token}&pin={pin}&endpoint={}&name={}&ca={}&nonce={qr_nonce}",
            host.endpoint_id,
            url_encode(&host.name),
            host.ca_pubkey.as_deref().unwrap_or(""),
        );
        let session = PairingSession {
            token: token.clone(),
            pin: pin.clone(),
            qr_nonce,
            status: PairingStatus::Pending,
            host: host.clone(),
            client: None,
            attempts_left: MAX_ATTEMPTS,
            created_at: now,
            expires_at: now + SESSION_TTL_SECONDS,
        };
        sessions.by_pin.insert(pin.clone(), token.clone());
        sessions.by_token.insert(token.clone(), session);

        PairingCreated {
            token,
            pin,
            qr_payload,
            expires_in: SESSION_TTL_SECONDS,
            host,
        }
    }

    pub fn get_session(&self, token: &str) -> Option<PairingSession> {
        let mut sessions = self.write();
        sessions.purge_expired(now_ts());
        sessions.by_token.get(token).cloned()
    }

    /// Client joins by 6-digit PIN or session token; malformed client data burns one attempt, and an
    /// exhausted session is cancelled on the next try.
    pub fn join_session(
        &self,
        pin_or_token: &str,
        request: PairingJoinRequest,
    ) -> Result<PairingSession, PairingError> {
        let clean = pin_or_token.trim();
        let now = now_ts();
        let mut sessions = self.write();
        sessions.purge_expired(now);

        let token = if clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_digit()) {
            sessions.by_pin.get(clean).cloned().ok_or_else(|| {
                PairingError::Invalid("Pairing PIN is wrong or the session has expired.".to_string())
            })?
        } else {
            clean.to_string()
        };

        let Some(session) = sessions.by_token.get_mut(&token) else {
            return Err(PairingError::Invalid(
                "Pairing session not found or has expired.".to_string(),
            ));
        };
        if session.status != PairingStatus::Pending {
            return Err(PairingError::Conflict(format!(
                "Pairing session is already '{}'.",
                session.status.as_str()
            )));
        }
        if session.attempts_left == 0 {
            sessions.remove(&token);
            return Err(PairingError::Conflict(
                "Pairing attempt limit reached; the session was cancelled for security.".to_string(),
            ));
        }

        let endpoint_id = request.endpoint_id.trim();
        if !is_hex64(endpoint_id) {
            session.attempts_left -= 1;
            return Err(PairingError::Invalid(
                "Client endpoint ID must be 64 valid hexadecimal characters.".to_string(),
            ));
        }

        session.client = Some(PairingClient {
            endpoint_id: endpoint_id.to_ascii_lowercase(),
            name: request
                .name
                .map(|n| n.trim().to_string())
                .unwrap_or_else(|| DEFAULT_CLIENT_NAME.to_string()),
            ca_pubkey: request
                .ca_pubkey
                .map(|c| c.trim().to_ascii_lowercase())
                .filter(|c| !c.is_empty()),
            joined_at: now,
        });
        session.status = PairingStatus::Requested;
        Ok(session.clone())
    }

    /// Host approves or rejects the pending request; on approval the caller registers the client as a trusted contact.
    pub fn confirm_session(
        &self,
        token: &str,
        approved: bool,
    ) -> Result<PairingSession, PairingError> {
        let mut sessions = self.write();
        sessions.purge_expired(now_ts());
        let Some(session) = sessions.by_token.get_mut(token) else {
            return Err(PairingError::Invalid(
                "Pairing session not found or has expired.".to_string(),
            ));
        };
        if session.status != PairingStatus::Requested || session.client.is_none() {
            return Err(PairingError::Conflict(
                "No pairing request is awaiting confirmation.".to_string(),
            ));
        }
        session.status = if approved {
            PairingStatus::Approved
        } else {
            PairingStatus::Rejected
        };
        Ok(session.clone())
    }

    pub fn cancel_session(&self, token: &str) {
        self.write().remove(token);
    }
}

fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn random_pin() -> String {
    format!("{:06}", rand::rng().random_range(0..1_000_000u32))
}

fn random_nonce() -> String {
    hex::encode(rand::rng().random::<[u8; 16]>())
}

fn is_hex64(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `application/x-www-form-urlencoded` encoding (space as `+`).
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> P2pPairingService {
        P2pPairingService::new(Arc::new(P2pService::default()))
    }

    fn join(endpoint_id: &str) -> PairingJoinRequest {
        PairingJoinRequest {
            endpoint_id: endpoint_id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn pins_are_six_digits_and_unique_among_live_sessions() {
        let svc = service();
        let pins: std::collections::HashSet<String> = (0..50)
            .map(|_| svc.create_session(svc.facade_host(None), None).pin)
            .collect();
        assert_eq!(pins.len(), 50);
        assert!(pins.iter().all(|p| p.len() == 6 && p.bytes().all(|b| b.is_ascii_digit())));
    }

    #[test]
    fn malformed_joins_exhaust_attempts_then_cancel_the_session() {
        let svc = service();
        let created = svc.create_session(svc.facade_host(None), None);
        for _ in 0..MAX_ATTEMPTS {
            assert!(matches!(
                svc.join_session(&created.pin, join("nope")),
                Err(PairingError::Invalid(_))
            ));
        }
        assert!(matches!(
            svc.join_session(&created.pin, join(&"a".repeat(64))),
            Err(PairingError::Conflict(_))
        ));
        assert!(svc.get_session(&created.token).is_none());
    }

    #[test]
    fn approve_flow_moves_through_requested_to_approved() {
        let svc = service();
        let created = svc.create_session(svc.facade_host(Some("Tablet".into())), Some("n".into()));
        let joined = svc.join_session(&created.token, join(&"AB".repeat(32))).unwrap();
        assert_eq!(joined.status, PairingStatus::Requested);
        assert_eq!(joined.client.as_ref().unwrap().endpoint_id, "ab".repeat(32));
        assert!(matches!(
            svc.join_session(&created.pin, join(&"cd".repeat(32))),
            Err(PairingError::Conflict(_))
        ));
        let confirmed = svc.confirm_session(&created.token, true).unwrap();
        assert_eq!(confirmed.status, PairingStatus::Approved);
        assert!(matches!(
            svc.confirm_session(&created.token, true),
            Err(PairingError::Conflict(_))
        ));
    }
}
