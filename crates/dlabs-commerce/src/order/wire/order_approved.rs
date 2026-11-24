use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation;
use dlabs_licensing::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Wire object #4: seller approves and links license matching `App\Plugins\DMarket\Order\OrderApproved`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderApproved {
    pub network_id: String,
    pub order_id: String,
    pub approval_id: String,
    pub license_id: String,
    pub license_event_hash: String,
    pub approved_at: i64,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for OrderApproved {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_ORDER_APPROVED
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "approval_id": self.approval_id,
            "license_id": self.license_id,
            "license_event_hash": self.license_event_hash,
            "approved_at": self.approved_at,
        }))
    }
}

impl OrderApproved {
    pub fn sign(&mut self, secret_seed_hex: &str) -> Result<String, CanonicalError> {
        let sig = self.sign_with(secret_seed_hex)?;
        self.signature = sig.clone();
        Ok(sig)
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        self.signature_valid_for(&self.signature, public_key_hex)
    }

    pub fn to_value(&self) -> Result<Value, CanonicalError> {
        let mut val = self.payload()?;
        if let Value::Object(ref mut map) = val {
            map.insert("signature".to_string(), json!(self.signature));
        }
        Ok(val)
    }
}
