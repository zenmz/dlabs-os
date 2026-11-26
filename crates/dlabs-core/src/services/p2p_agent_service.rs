use serde_json::{json, Value};

/// Local agent profile and peer-agent helpers over stored settings and the contact list.
#[derive(Debug, Clone, Copy)]
pub struct P2pAgentService;

/// Settings key holding the local agent profile.
pub const AGENT_PROFILE_KEY: &str = "p2p_agent_profile";

impl P2pAgentService {
    pub fn default_local_profile() -> Value {
        json!({
            "name": "DLabs AI Assistant",
            "role": "general",
            "capabilities": ["task_execution", "code_review"],
            "bio": "Local AI assistant integrated with DLabsOS.",
        })
    }

    /// Stored profile fields override the defaults key by key.
    pub fn local_profile_from_stored(stored: Option<Value>) -> Value {
        let mut profile = Self::default_local_profile();
        if let (Some(Value::Object(stored)), Value::Object(target)) = (stored, &mut profile) {
            target.extend(stored);
        }
        profile
    }

    /// Blank `name`/`role` and absent fields keep the current value; `bio` may be cleared.
    pub fn apply_local_profile_update(current: &Value, data: &Value) -> Value {
        let non_blank = |key: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| Value::String(s.to_string()))
                .unwrap_or_else(|| current.get(key).cloned().unwrap_or(Value::Null))
        };
        let capabilities = match data.get("capabilities").and_then(Value::as_array) {
            Some(items) => {
                let mut unique: Vec<String> = Vec::new();
                for item in items.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()) {
                    if !unique.iter().any(|u| u == item) {
                        unique.push(item.to_string());
                    }
                }
                json!(unique)
            }
            None => current.get("capabilities").cloned().unwrap_or_else(|| json!([])),
        };
        let bio = match data.get("bio") {
            Some(Value::String(bio)) => Value::String(bio.trim().to_string()),
            _ => current.get("bio").cloned().unwrap_or(Value::Null),
        };
        json!({
            "name": non_blank("name"),
            "role": non_blank("role"),
            "capabilities": capabilities,
            "bio": bio,
        })
    }

    /// Peer agents derived from the visible contact list, excluding this node.
    pub fn peer_agents_from_contacts(contacts: &[Value], self_endpoint_id: &str) -> Vec<Value> {
        contacts
            .iter()
            .filter_map(|c| {
                let endpoint_id = c.get("endpoint_id").and_then(Value::as_str).unwrap_or_default();
                if endpoint_id.is_empty() || endpoint_id == self_endpoint_id {
                    return None;
                }
                let display_name = ["local_name", "nickname"]
                    .iter()
                    .find_map(|key| c.get(*key).and_then(Value::as_str))
                    .map(str::to_string)
                    .unwrap_or_else(|| endpoint_id.chars().take(12).collect());
                Some(json!({
                    "endpoint_id": endpoint_id,
                    "name": format!("{display_name} Agent"),
                    "peer_name": display_name,
                    "role": c.get("role").and_then(Value::as_str).unwrap_or("peer_agent"),
                    "trusted": c.get("trusted").and_then(Value::as_bool).unwrap_or(false),
                    "online": !c.get("stale").and_then(Value::as_bool).unwrap_or(false),
                }))
            })
            .collect()
    }
}
