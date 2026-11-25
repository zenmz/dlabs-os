use crate::canonical::{Canonical, CanonicalError};
use crate::domain_separation;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const TYPE_ISSUE: &str = "issue";
pub const TYPE_RENEW: &str = "renew";
pub const TYPE_MIGRATE: &str = "migrate";
pub const TYPE_REVOKE: &str = "revoke";

pub const KIND_LIFETIME: &str = "lifetime";
pub const KIND_SUBSCRIPTION: &str = "subscription";

/// Private license payload matching `App\Licensing\License\LicensePayload`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicensePayload {
    pub network_id: String,
    pub payload_type: String,
    pub commitment_salt: String,
    pub license_id: String,
    pub product_id: String,
    pub kind: String,
    pub node_pubkey: Option<String>,
    pub issued_at: i64,
    pub effective_expiry: Option<i64>,
    pub terms_hash: String,
    pub replaces_commitment: Option<String>,
    pub order_ref_hash: Option<String>,
    pub reason_code: Option<String>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl LicensePayload {
    pub fn to_value(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "payload_type": self.payload_type,
            "commitment_salt": self.commitment_salt,
            "license_id": self.license_id,
            "product_id": self.product_id,
            "kind": self.kind,
            "node_pubkey": self.node_pubkey,
            "issued_at": self.issued_at,
            "effective_expiry": self.effective_expiry,
            "terms_hash": self.terms_hash,
            "replaces_commitment": self.replaces_commitment,
            "order_ref_hash": self.order_ref_hash,
            "reason_code": self.reason_code,
        })
    }

    /// Computes commitment: sha256(LICENSE_PAYLOAD_TAG || canonical(payload))
    pub fn commitment(&self) -> Result<String, CanonicalError> {
        let val = self.to_value();
        let canonical_str = Canonical::encode(&val)?;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(domain_separation::LICENSE_PAYLOAD_TAG.as_bytes());
        bytes.extend_from_slice(canonical_str.as_bytes());
        Ok(Canonical::sha256_hex(&bytes))
    }
}
