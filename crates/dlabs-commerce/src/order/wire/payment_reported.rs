use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation;
use dlabs_licensing::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Wire object #3: buyer reports a manual transfer matching `App\Plugins\DMarket\Order\PaymentReported`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentReported {
    pub network_id: String,
    pub order_id: String,
    pub transfer_reference: String,
    pub transfer_time_claimed: i64,
    pub amount_claimed: i64,
    pub proof_blob_id: Option<String>,
    /// The public channel the buyer paid into (`{kind, label}`), hashed only when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_channel: Option<Value>,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for PaymentReported {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_PAYMENT_REPORTED
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        let mut base = serde_json::Map::new();
        base.insert("schema_version".into(), json!(self.schema_version));
        base.insert("network_id".into(), json!(self.network_id));
        base.insert("order_id".into(), json!(self.order_id));
        base.insert("transfer_reference".into(), json!(self.transfer_reference));
        base.insert("transfer_time_claimed".into(), json!(self.transfer_time_claimed));
        base.insert("amount_claimed".into(), json!(self.amount_claimed));
        base.insert("proof_blob_id".into(), json!(self.proof_blob_id));
        if let Some(channel) = &self.payment_channel {
            base.insert("payment_channel".into(), channel.clone());
        }
        Ok(Value::Object(base))
    }
}

impl PaymentReported {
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
