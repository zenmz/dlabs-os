use crate::canonical::{Canonical, CanonicalError};
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Binds a signer cert to a P2P endpoint matching `App\Licensing\Cert\SignerEndpointBinding`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignerEndpointBinding {
    pub network_id: String,
    pub binding_id: String,
    pub signer_cert_id: String,
    pub signer_pubkey: String,
    pub endpoint_id: String,
    pub encryption_pubkey: String,
    pub binding_sequence: u64,
    pub not_before: i64,
    pub not_after: i64,
    #[serde(default)]
    pub signature_by_signer_key: String,
    #[serde(default)]
    pub signature_by_endpoint_key: Option<String>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for SignerEndpointBinding {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_SIGNER_ENDPOINT_BINDING
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "binding_id": self.binding_id,
            "signer_cert_id": self.signer_cert_id,
            "signer_pubkey": self.signer_pubkey,
            "endpoint_id": self.endpoint_id,
            "encryption_pubkey": self.encryption_pubkey,
            "binding_sequence": self.binding_sequence,
            "not_before": self.not_before,
            "not_after": self.not_after,
        }))
    }
}

impl SignerEndpointBinding {
    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.not_before && timestamp <= self.not_after
    }

    pub fn is_fully_valid(&self) -> bool {
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature_by_signer_key, &self.signer_pubkey),
            Err(_) => false,
        }
    }
}
