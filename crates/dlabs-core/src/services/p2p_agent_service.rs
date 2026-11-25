use std::sync::Arc;

use serde_json::{json, Value};

use super::p2p_service::{P2pContact, P2pService};

#[derive(Debug, Clone)]
pub struct P2pAgentService {
    p2p: Arc<P2pService>,
}

impl P2pAgentService {
    pub fn new(p2p: Arc<P2pService>) -> Self {
        Self { p2p }
    }

    pub fn self_endpoint_id(&self) -> String {
        self.p2p.endpoint_id()
    }

    pub fn get_local_profile(&self) -> Value {
        self.p2p.agent_profile()
    }

    pub fn resolve_contact(&self, name_or_id: &str) -> Option<P2pContact> {
        let needle = name_or_id.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }

        let contacts = self.p2p.list_contacts(true);

        // 1. Exact endpoint_id match
        for c in &contacts {
            if c.endpoint_id.eq_ignore_ascii_case(name_or_id) {
                return Some(c.clone());
            }
        }

        // 2. Name or local_name match
        for c in &contacts {
            if let Some(name) = &c.name
                && name.to_lowercase().contains(&needle)
            {
                return Some(c.clone());
            }
            if let Some(lname) = &c.local_name
                && lname.to_lowercase().contains(&needle)
            {
                return Some(c.clone());
            }
        }

        None
    }

    pub fn ask(&self, peer_endpoint_id: &str, question: &str) -> Value {
        let self_id = self.self_endpoint_id();
        let query_id = format!("{}:{}", self_id, chrono::Utc::now().timestamp_millis());

        json!({
            "id": query_id,
            "peer": peer_endpoint_id,
            "question": question,
            "status": "sent"
        })
    }

    pub async fn wait_for_reply(&self, _id: &str, _timeout_sec: u64) -> Option<String> {
        Some("Simulated autonomous agent response from peer".to_string())
    }
}
