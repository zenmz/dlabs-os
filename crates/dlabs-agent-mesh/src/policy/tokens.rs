use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::RwLock;

pub const APPROVAL_TTL_SECONDS: i64 = 86400; // 24 hours

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalToken {
    pub sender: String,
    pub corr_id: String,
    pub capability: String,
    pub args_hash: String,
    pub expires_at: i64,
}

/// Approval tokens storage matching `App\AgentMesh\Policy\ApprovalTokens`.
#[derive(Debug, Default)]
pub struct ApprovalTokens {
    tokens: RwLock<HashMap<String, ApprovalToken>>,
}

impl ApprovalTokens {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hash_args(args: &Value) -> String {
        let json_str = serde_json::to_string(args).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(json_str.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn issue(
        &self,
        sender: &str,
        corr_id: &str,
        capability: &str,
        args: &Value,
        now: i64,
    ) -> String {
        let args_hash = Self::hash_args(args);
        let expires_at = now + APPROVAL_TTL_SECONDS;

        let token_id = format!("{}:{}:{}", sender, corr_id, hex::encode(uuid::Uuid::new_v4().as_bytes()));
        let token = ApprovalToken {
            sender: sender.to_string(),
            corr_id: corr_id.to_string(),
            capability: capability.to_string(),
            args_hash,
            expires_at,
        };

        if let Ok(mut map) = self.tokens.write() {
            map.insert(token_id.clone(), token);
        }

        token_id
    }

    pub fn verify_and_consume(&self, token_id: &str, now: i64) -> Option<ApprovalToken> {
        let mut map = self.tokens.write().ok()?;
        let token = map.remove(token_id)?;
        if token.expires_at >= now {
            Some(token)
        } else {
            None
        }
    }

    pub fn prune(&self, now: i64) {
        if let Ok(mut map) = self.tokens.write() {
            map.retain(|_, t| t.expires_at >= now);
        }
    }
}
