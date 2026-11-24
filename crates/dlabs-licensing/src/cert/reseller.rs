use super::root_policy::SignatureEntry;
use crate::canonical::CanonicalError;
use crate::capability::ProductScope;
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Reseller cert with bounded quota matching `App\Licensing\Cert\ResellerCert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResellerCert {
    pub network_id: String,
    pub cert_id: String,
    pub reseller_pubkey: String,
    pub display_name_hash: Option<String>,
    pub product_scope: Vec<String>,
    pub allowed_kinds: Vec<String>,
    pub max_subscription_days: Option<i64>,
    pub base_quota: i64,
    pub reseller_agreement_hash: String,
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

impl SignedStruct for ResellerCert {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_RESELLER_CERT
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "cert_id": self.cert_id,
            "reseller_pubkey": self.reseller_pubkey,
            "display_name_hash": self.display_name_hash,
            "product_scope": self.product_scope,
            "allowed_kinds": self.allowed_kinds,
            "max_subscription_days": self.max_subscription_days,
            "base_quota": self.base_quota,
            "reseller_agreement_hash": self.reseller_agreement_hash,
            "not_before": self.not_before,
            "not_after": self.not_after,
            "root_epoch": self.root_epoch,
        }))
    }
}

impl ResellerCert {
    pub fn is_valid_at(&self, timestamp: i64) -> bool {
        timestamp >= self.not_before && timestamp <= self.not_after
    }

    pub fn allows_product(&self, product_id: &str) -> bool {
        ProductScope::matches(&self.product_scope, product_id)
    }

    pub fn allows_kind(&self, kind: &str) -> bool {
        self.allowed_kinds.iter().any(|k| k == kind)
    }
}
