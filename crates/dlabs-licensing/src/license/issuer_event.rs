use crate::canonical::CanonicalError;
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ACTION_ISSUE: &str = "issue";
pub const ACTION_RENEW: &str = "renew";
pub const ACTION_MIGRATE: &str = "migrate";
pub const ACTION_REVOKE: &str = "revoke";

/// Public signed event in the per-issuer license chain matching `App\Licensing\License\IssuerEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuerEvent {
    pub network_id: String,
    pub event_id: String,
    pub issuer_pubkey: String,
    pub issuer_cert_id: String,
    pub sequence: u64,
    pub prev_event_hash: Option<String>,
    pub issue_counter: u64,
    pub action: String,
    pub license_commitment: String,
    pub replaces_commitment: Option<String>,
    pub issued_at: i64,
    pub authorization_refs: Vec<String>,
    pub signature: Option<String>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for IssuerEvent {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_LICENSE_EVENT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "event_id": self.event_id,
            "issuer_pubkey": self.issuer_pubkey,
            "issuer_cert_id": self.issuer_cert_id,
            "sequence": self.sequence,
            "prev_event_hash": self.prev_event_hash,
            "issue_counter": self.issue_counter,
            "action": self.action,
            "license_commitment": self.license_commitment,
            "replaces_commitment": self.replaces_commitment,
            "issued_at": self.issued_at,
            "authorization_refs": self.authorization_refs,
        }))
    }
}

impl IssuerEvent {
    pub fn event_hash(&self) -> Result<String, CanonicalError> {
        self.content_hash()
    }

    pub fn with_signature(mut self, sig: String) -> Self {
        self.signature = Some(sig);
        self
    }
}
