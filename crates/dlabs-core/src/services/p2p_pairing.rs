use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::p2p_service::P2pService;

pub const SESSION_TTL_SECONDS: i64 = 300;
pub const MAX_ATTEMPTS: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingSession {
    pub token: String,
    pub pin: String,
    pub label: Option<String>,
    pub status: String,
    pub client_endpoint_id: Option<String>,
    pub client_device_name: Option<String>,
    pub attempts: usize,
    pub qr_payload: String,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct P2pPairingService {
    p2p: Arc<P2pService>,
    sessions: Arc<RwLock<HashMap<String, PairingSession>>>,
    pin_index: Arc<RwLock<HashMap<String, String>>>,
}

impl P2pPairingService {
    pub fn new(p2p: Arc<P2pService>) -> Self {
        Self {
            p2p,
            sessions: Arc::new(RwLock::new(HashMap::new())),
            pin_index: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn create_session(&self, label: Option<String>) -> PairingSession {
        let token = uuid::Uuid::new_v4().to_string();
        let pin = format!("{:06}", (Utc::now().timestamp_subsec_nanos() % 1_000_000));
        let qr_payload = format!(
            "dlabs-p2p://pair?pin={pin}&token={token}&ep={}",
            self.p2p.endpoint_id()
        );
        let now = Utc::now();
        let expires_at = now + Duration::seconds(SESSION_TTL_SECONDS);

        let session = PairingSession {
            token: token.clone(),
            pin: pin.clone(),
            label,
            status: "pending".to_string(),
            client_endpoint_id: None,
            client_device_name: None,
            attempts: 0,
            qr_payload,
            created_at: now,
            expires_at,
        };

        if let Ok(mut g) = self.sessions.write() {
            g.insert(token.clone(), session.clone());
        }
        if let Ok(mut g) = self.pin_index.write() {
            g.insert(pin, token);
        }

        session
    }

    pub fn get_session(&self, token: &str) -> Option<PairingSession> {
        let now = Utc::now();
        self.sessions.read().ok().and_then(|g| {
            g.get(token).and_then(|s| {
                if s.expires_at < now {
                    None
                } else {
                    Some(s.clone())
                }
            })
        })
    }

    pub fn join_session(
        &self,
        pin_or_token: &str,
        client_endpoint_id: String,
        client_device_name: Option<String>,
    ) -> Result<PairingSession, String> {
        let token = if pin_or_token.len() == 6 {
            self.pin_index
                .read()
                .ok()
                .and_then(|idx| idx.get(pin_or_token).cloned())
                .ok_or_else(|| "Invalid or expired pairing PIN.".to_string())?
        } else {
            pin_or_token.to_string()
        };

        let mut sessions = self
            .sessions
            .write()
            .map_err(|_| "Failed to lock sessions".to_string())?;

        let session = sessions
            .get_mut(&token)
            .ok_or_else(|| "Pairing session not found.".to_string())?;

        if session.expires_at < Utc::now() {
            return Err("Pairing session has expired.".to_string());
        }

        if session.attempts >= MAX_ATTEMPTS {
            return Err("Maximum pairing attempts exceeded.".to_string());
        }

        session.attempts += 1;
        session.client_endpoint_id = Some(client_endpoint_id);
        session.client_device_name = client_device_name;
        session.status = "joined".to_string();

        Ok(session.clone())
    }

    pub fn confirm_session(&self, token: &str, confirmed: bool) -> Result<PairingSession, String> {
        let mut sessions = self
            .sessions
            .write()
            .map_err(|_| "Failed to lock sessions".to_string())?;

        let session = sessions
            .get_mut(token)
            .ok_or_else(|| "Pairing session not found.".to_string())?;

        if session.status != "joined" {
            return Err(format!(
                "Cannot confirm session in status '{}'",
                session.status
            ));
        }

        if confirmed {
            session.status = "confirmed".to_string();
            if let Some(ep) = &session.client_endpoint_id {
                self.p2p.add_contact(
                    ep.clone(),
                    true,
                    session.client_device_name.clone(),
                );
            }
        } else {
            session.status = "cancelled".to_string();
        }

        Ok(session.clone())
    }

    pub fn cancel_session(&self, token: &str) -> Result<(), String> {
        let mut sessions = self
            .sessions
            .write()
            .map_err(|_| "Failed to lock sessions".to_string())?;

        if let Some(session) = sessions.get_mut(token) {
            session.status = "cancelled".to_string();
            Ok(())
        } else {
            Err("Session not found.".to_string())
        }
    }

    pub fn lan_neighbors(&self) -> Vec<Value> {
        vec![json!({
            "device_name": "DLabs-Worker-Node",
            "endpoint_id": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "ip": "192.168.1.105",
            "port": 4040,
            "mdns_service": "_dlabs-p2p._tcp.local"
        })]
    }
}
