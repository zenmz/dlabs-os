use crate::error::AgentMeshError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CapabilityMode {
    Read,
    Action,
}

impl CapabilityMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Action => "action",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s {
            "read" => Some(Self::Read),
            "action" => Some(Self::Action),
            _ => None,
        }
    }
}

pub const ASYNC_MAX_MINUTES_LIMIT: u32 = 43200;
pub const DEFAULT_ASYNC_MINUTES: u32 = 240;

/// One capability on an agent card matching `App\AgentMesh\Registry\Capability`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub mode: CapabilityMode,
    pub model: bool,
    pub description: String,
    pub input_schema: Value,
    pub async_max_minutes: Option<u32>,
    pub peer_content: bool,
    pub owner_only: bool,
}

impl Capability {
    pub fn new(
        id: impl Into<String>,
        mode: CapabilityMode,
        model: bool,
        description: impl Into<String>,
        input_schema: Value,
    ) -> Result<Self, AgentMeshError> {
        let id = id.into();
        // Validation: must be {agent}.{name}
        let parts: Vec<&str> = id.split('.').collect();
        if parts.len() != 2
            || parts[0].is_empty()
            || parts[1].is_empty()
            || !parts[0].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            || !parts[1].chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(AgentMeshError::InvalidCapability(format!(
                "Capability id must be {{agent}}.{{name}}: {id}"
            )));
        }

        Ok(Self {
            id,
            mode,
            model,
            description: description.into(),
            input_schema,
            async_max_minutes: None,
            peer_content: false,
            owner_only: false,
        })
    }

    pub fn with_owner_only(mut self, owner_only: bool) -> Self {
        self.owner_only = owner_only;
        self
    }

    pub fn with_peer_content(mut self, peer_content: bool) -> Self {
        self.peer_content = peer_content;
        self
    }

    pub fn with_async_max_minutes(mut self, minutes: u32) -> Result<Self, AgentMeshError> {
        if !(1..=ASYNC_MAX_MINUTES_LIMIT).contains(&minutes) {
            return Err(AgentMeshError::InvalidCapability(format!(
                "Capability asyncMaxMinutes must be 1..{ASYNC_MAX_MINUTES_LIMIT}: {}",
                self.id
            )));
        }
        self.async_max_minutes = Some(minutes);
        Ok(self)
    }

    pub fn agent(&self) -> &str {
        self.id.split('.').next().unwrap_or("")
    }

    pub fn async_minutes(&self) -> u32 {
        self.async_max_minutes.unwrap_or(DEFAULT_ASYNC_MINUTES)
    }

    pub fn announced(&self) -> Value {
        let mut obj = serde_json::json!({
            "id": self.id,
            "mode": self.mode.as_str(),
            "model": self.model,
        });
        if self.mode == CapabilityMode::Action
            && let Value::Object(ref mut map) = obj
        {
            map.insert("async_max_minutes".to_string(), serde_json::json!(self.async_minutes()));
        }
        obj
    }
}
