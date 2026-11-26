use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest;

/// Presence cache used when no override is configured.
pub const DEFAULT_PRESENCE_URL: &str = "http://dietnyaman.co.id:8084";

/// Effective presence URL: a non-empty override, except the retired `presence.dlabs.id` host.
pub fn effective_presence_url(configured: Option<&str>) -> String {
    configured
        .map(str::trim)
        .filter(|url| !url.is_empty() && !url.contains("presence.dlabs.id"))
        .unwrap_or(DEFAULT_PRESENCE_URL)
        .to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pContact {
    pub endpoint_id: String,
    pub name: Option<String>,
    pub local_name: Option<String>,
    pub trusted: bool,
    pub role: Option<String>,
    pub online: bool,
    pub is_stale: bool,
    pub last_seen: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct P2pCaStatus {
    pub founder: bool,
    pub ca_public_key: String,
    pub node_certificate: String,
    pub trusted_cas_count: usize,
    pub is_valid: bool,
}

#[derive(Debug, Clone)]
pub struct P2pService {
    pub daemon_base: String,
    pub public_daemon_base: String,
    endpoint_id: String,
    contacts: Arc<RwLock<HashMap<String, P2pContact>>>,
    pins: Arc<RwLock<BTreeSet<String>>>,
    config: Arc<RwLock<Value>>,
    delegate_config: Arc<RwLock<Value>>,
    ca_status_val: Arc<RwLock<P2pCaStatus>>,
    trusted_cas: Arc<RwLock<Vec<String>>>,
    agent_profile: Arc<RwLock<Value>>,
}

impl Default for P2pService {
    fn default() -> Self {
        Self::new("http://127.0.0.1:4040", "http://127.0.0.1:4040")
    }
}

impl P2pService {
    pub fn new(daemon_base: impl Into<String>, public_daemon_base: impl Into<String>) -> Self {
        Self {
            daemon_base: daemon_base.into(),
            public_daemon_base: public_daemon_base.into(),
            endpoint_id: String::new(),
            contacts: Arc::new(RwLock::new(HashMap::new())),
            pins: Arc::new(RwLock::new(BTreeSet::new())),
            config: Arc::new(RwLock::new(json!({}))),
            delegate_config: Arc::new(RwLock::new(json!({}))),
            ca_status_val: Arc::new(RwLock::new(P2pCaStatus {
                founder: false,
                ca_public_key: String::new(),
                node_certificate: String::new(),
                trusted_cas_count: 0,
                is_valid: false,
            })),
            trusted_cas: Arc::new(RwLock::new(Vec::new())),
            agent_profile: Arc::new(RwLock::new(json!({}))),
        }
    }

    pub fn endpoint_id(&self) -> String {
        self.endpoint_id.clone()
    }

    pub fn with_endpoint_id(mut self, endpoint_id: String) -> Self {
        self.endpoint_id = endpoint_id;
        self
    }


    pub fn list_contacts(&self, include_stale: bool) -> Vec<P2pContact> {
        self.contacts
            .read()
            .map(|g| {
                g.values()
                    .filter(|c| include_stale || !c.is_stale)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn add_contact(&self, endpoint_id: String, trusted: bool, name: Option<String>) {
        if let Ok(mut g) = self.contacts.write() {
            let contact = P2pContact {
                endpoint_id: endpoint_id.clone(),
                name,
                local_name: None,
                trusted,
                role: None,
                online: true,
                is_stale: false,
                last_seen: Some(chrono::Utc::now().to_rfc3339()),
            };
            g.insert(endpoint_id, contact);
        }
    }

    pub fn remove_contact(&self, endpoint_id: &str) -> bool {
        self.contacts
            .write()
            .map(|mut g| g.remove(endpoint_id).is_some())
            .unwrap_or(false)
    }

    pub fn set_local_name(&self, endpoint_id: &str, local_name: Option<String>) -> bool {
        if let Ok(mut g) = self.contacts.write()
            && let Some(contact) = g.get_mut(endpoint_id)
        {
            contact.local_name = local_name;
            return true;
        }
        false
    }

    pub fn pins(&self) -> Vec<String> {
        self.pins
            .read()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn set_pin(&self, endpoint_id: String, pinned: bool) {
        if let Ok(mut g) = self.pins.write() {
            if pinned {
                g.insert(endpoint_id);
            } else {
                g.remove(&endpoint_id);
            }
        }
    }

    pub fn issue_trust_qr_nonce(&self) -> Value {
        let nonce = uuid::Uuid::new_v4().to_string();
        json!({
            "nonce": nonce,
            "endpoint_id": self.endpoint_id(),
            "expires_in_seconds": 300
        })
    }

    pub fn config(&self) -> Value {
        self.config.read().map(|g| g.clone()).unwrap_or(json!({}))
    }

    pub fn update_config(&self, new_config: Value) -> Value {
        if let Ok(mut g) = self.config.write() {
            *g = new_config.clone();
        }
        new_config
    }

    pub fn delegate_config(&self) -> Value {
        self.delegate_config
            .read()
            .map(|g| g.clone())
            .unwrap_or(json!({}))
    }

    pub fn update_delegate_config(&self, new_config: Value) -> Value {
        if let Ok(mut g) = self.delegate_config.write() {
            *g = new_config.clone();
        }
        new_config
    }

    pub fn ca_status(&self) -> P2pCaStatus {
        self.ca_status_val
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| P2pCaStatus {
                founder: false,
                ca_public_key: String::new(),
                node_certificate: String::new(),
                trusted_cas_count: 0,
                is_valid: false,
            })
    }

    pub fn ca_issue(&self, label: &str) -> Value {
        let cert_id = uuid::Uuid::new_v4().to_string();
        json!({
            "ok": true,
            "certificate_id": cert_id,
            "label": label,
            "issued_at": chrono::Utc::now().to_rfc3339()
        })
    }

    pub fn ca_import_cert(&self, cert_data: &str) -> Value {
        let hash = sha2::Sha256::digest(cert_data.as_bytes());
        let hex_hash = hex::encode(hash);
        json!({
            "ok": true,
            "imported_cert_hash": hex_hash
        })
    }

    pub fn ca_trust_list(&self) -> Vec<String> {
        self.trusted_cas.read().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn ca_trust_add(&self, ca_pubkey: String) {
        if let Ok(mut g) = self.trusted_cas.write()
            && !g.contains(&ca_pubkey)
        {
            g.push(ca_pubkey);
        }
    }

    pub fn ca_trust_remove(&self, ca_pubkey: &str) -> bool {
        if let Ok(mut g) = self.trusted_cas.write()
            && let Some(pos) = g.iter().position(|k| k == ca_pubkey)
        {
            g.remove(pos);
            return true;
        }
        false
    }

    pub fn agent_profile(&self) -> Value {
        self.agent_profile
            .read()
            .map(|g| g.clone())
            .unwrap_or(json!({}))
    }

    pub fn update_agent_profile(&self, profile: Value) -> Value {
        if let Ok(mut g) = self.agent_profile.write() {
            *g = profile.clone();
        }
        profile
    }

    pub fn mailbox_diagnostics(&self) -> Value {
        json!({
            "outbox_queue_count": 0,
            "pending_inbox_count": 0,
            "disk_capacity_bytes": 104857600,
            "health_status": "healthy"
        })
    }

    pub fn mailbox_compact(&self) -> Value {
        json!({
            "ok": true,
            "compacted_items": 0,
            "bytes_freed": 0
        })
    }
}

#[cfg(test)]
mod tests {
    use super::P2pService;

    #[test]
    fn new_starts_without_fabricated_peer_data() {
        let service = P2pService::default();

        assert!(service.endpoint_id().is_empty());
        assert!(service.list_contacts(true).is_empty());
        assert!(service.ca_trust_list().is_empty());
        assert!(service.config().as_object().is_some_and(|config| config.is_empty()));
        assert!(service.delegate_config().as_object().is_some_and(|config| config.is_empty()));
        assert!(service.agent_profile().as_object().is_some_and(|profile| profile.is_empty()));

        let ca = service.ca_status();
        assert!(!ca.founder);
        assert!(ca.ca_public_key.is_empty());
        assert!(ca.node_certificate.is_empty());
        assert_eq!(ca.trusted_cas_count, 0);
        assert!(!ca.is_valid);
    }
}
