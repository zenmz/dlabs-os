use crate::canonical::CanonicalError;
use crate::cert::SignatureEntry;
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ACTION_CERT_ISSUE: &str = "cert-issue";
pub const ACTION_CERT_REVOKE: &str = "cert-revoke";
pub const ACTION_QUOTA_TOPUP: &str = "quota-topup";
pub const ACTION_QUOTA_ADJUSTMENT: &str = "quota-adjustment";
pub const ACTION_CASCADE_REVOKE: &str = "cascade-revoke";
pub const ACTION_ROOT_ROTATE: &str = "root-rotate";

/// Governance event matching `App\Licensing\Governance\AuthorityEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorityEvent {
    pub network_id: String,
    pub event_id: String,
    pub action: String,
    pub authority_id: String,
    pub authority_pubkey: Option<String>,
    pub authority_sequence: u64,
    pub prev_authority_hash: Option<String>,
    pub payload: Value,
    pub root_epoch: u32,
    pub signature: Option<String>,
    pub root_signatures: Option<Vec<SignatureEntry>>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for AuthorityEvent {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_AUTHORITY_EVENT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "event_id": self.event_id,
            "action": self.action,
            "authority_id": self.authority_id,
            "authority_pubkey": self.authority_pubkey,
            "authority_sequence": self.authority_sequence,
            "prev_authority_hash": self.prev_authority_hash,
            "payload": self.payload,
            "root_epoch": self.root_epoch,
        }))
    }
}

impl AuthorityEvent {
    pub fn is_root_authored(&self) -> bool {
        self.authority_id.starts_with("root:epoch")
    }

    pub fn is_genesis(&self) -> bool {
        self.authority_sequence == 1
    }

    pub fn event_hash(&self) -> Result<String, CanonicalError> {
        self.content_hash()
    }
}
