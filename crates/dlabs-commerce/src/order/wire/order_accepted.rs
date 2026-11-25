use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation;
use dlabs_licensing::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Wire object #2: seller accepts the order matching `App\Plugins\DMarket\Order\OrderAccepted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderAccepted {
    pub network_id: String,
    pub order_id: String,
    pub accepted_offer_hash: String,
    pub amount_minor: i64,
    pub currency: String,
    pub payment_deadline: i64,
    pub payment_instructions: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for OrderAccepted {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_ORDER_ACCEPTED
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "accepted_offer_hash": self.accepted_offer_hash,
            "amount_minor": self.amount_minor,
            "currency": self.currency,
            "payment_deadline": self.payment_deadline,
            "payment_instructions": self.payment_instructions,
        }))
    }
}

impl OrderAccepted {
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
