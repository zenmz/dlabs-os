use super::root_policy::SignatureEntry;
use crate::canonical::CanonicalError;
use crate::capability::ProductScope;
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Release package signer cert matching `App\Licensing\Cert\ReleaseSignerCert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseSignerCert {
    pub network_id: String,
    pub cert_id: String,
    pub holder_pubkey: String,
    pub product_scope: Vec<String>,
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

impl SignedStruct for ReleaseSignerCert {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_RELEASE_SIGNER_CERT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "cert_id": self.cert_id,
            "holder_pubkey": self.holder_pubkey,
            "product_scope": self.product_scope,
            "capabilities": ["package.release"],
            "not_before": self.not_before,
            "not_after": self.not_after,
            "root_epoch": self.root_epoch,
        }))
    }
}

impl ReleaseSignerCert {
    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.not_before && timestamp <= self.not_after
    }

    pub fn allows_product(&self, product_id: &str) -> bool {
        ProductScope::matches(&self.product_scope, product_id)
    }
}
