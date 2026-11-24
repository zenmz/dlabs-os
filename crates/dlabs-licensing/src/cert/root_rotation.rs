use super::root_policy::{RootPolicy, SignatureEntry};
use crate::canonical::CanonicalError;
use crate::domain_separation;
use crate::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Root rotation requiring both old and new threshold signatures matching `App\Licensing\Cert\RootRotation`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootRotation {
    pub network_id: String,
    pub old_policy_hash: String,
    pub new_policy: RootPolicy,
    pub old_root_signatures: Vec<SignatureEntry>,
    pub new_root_signatures: Vec<SignatureEntry>,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for RootRotation {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_ROOT_ROTATION
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "old_policy_hash": self.old_policy_hash,
            "new_policy": self.new_policy.payload()?,
        }))
    }
}
