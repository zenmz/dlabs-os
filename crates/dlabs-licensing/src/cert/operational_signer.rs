use super::root_policy::SignatureEntry;
use crate::canonical::CanonicalError;
use crate::capability::{Capability, ProductScope};
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Operational signer cert matching `App\Licensing\Cert\OperationalSignerCert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationalSignerCert {
    pub network_id: String,
    pub cert_id: String,
    pub holder_pubkey: String,
    pub capabilities: Vec<String>,
    pub product_scope: Vec<String>,
    pub quota: Option<i64>,
    pub not_before: i64,
    pub not_after: i64,
    pub root_epoch: u32,
    #[serde(default)]
    pub root_signatures: Vec<SignatureEntry>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for OperationalSignerCert {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_OPERATIONAL_SIGNER_CERT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "cert_id": self.cert_id,
            "holder_pubkey": self.holder_pubkey,
            "capabilities": self.capabilities,
            "product_scope": self.product_scope,
            "quota": self.quota,
            "not_before": self.not_before,
            "not_after": self.not_after,
            "root_epoch": self.root_epoch,
        }))
    }
}

impl OperationalSignerCert {
    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.not_before && timestamp <= self.not_after
    }

    pub fn has_capability(&self, capability: Capability) -> bool {
        self.capabilities.iter().any(|c| c == capability.as_str())
    }

    pub fn allows_product(&self, product_id: &str) -> bool {
        ProductScope::matches(&self.product_scope, product_id)
    }
}
