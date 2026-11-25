use crate::error::AgentMeshError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Project identity on the mesh; `creator` is part of it,
/// so the same provider uid under another creator is another project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProjectRef {
    pub provider: String,
    pub uid: String,
    pub creator: String,
}

impl ProjectRef {
    pub fn new(
        provider: impl Into<String>,
        uid: impl Into<String>,
        creator: impl Into<String>,
    ) -> Result<Self, AgentMeshError> {
        let provider = provider.into();
        let uid = uid.into();
        let creator = creator.into();

        if provider.is_empty() || uid.is_empty() || provider.len() > 64 || uid.len() > 128 {
            return Err(AgentMeshError::InvalidProjectRef(
                "provider or uid length out of bounds".to_string(),
            ));
        }

        // Must be printable UTF-8 without control characters
        let combined = format!("{provider}{uid}");
        if combined.chars().any(|c| c.is_control()) {
            return Err(AgentMeshError::InvalidProjectRef(
                "provider and uid must not contain control characters".to_string(),
            ));
        }

        if !Self::is_endpoint_id(&creator) {
            return Err(AgentMeshError::InvalidProjectRef(
                "creator must be a 64-character lowercase hex string".to_string(),
            ));
        }

        Ok(Self {
            provider,
            uid,
            creator,
        })
    }

    pub fn key(&self) -> String {
        // Deterministic sha256 of [provider, uid, creator]
        let json_str = format!(
            "[\"{}\",\"{}\",\"{}\"]",
            self.provider, self.uid, self.creator
        );
        let mut hasher = Sha256::new();
        hasher.update(json_str.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn is_endpoint_id(value: &str) -> bool {
        value.len() == 64
            && value
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    }
}
