use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Buyer reply address matching `App\Commerce\Order\BuyerReplyAddress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuyerReplyAddress {
    pub endpoint_id: String,
    pub encryption_pubkey: String,
    pub valid_until: i64,
}

impl BuyerReplyAddress {
    pub fn new(endpoint_id: impl Into<String>, encryption_pubkey: impl Into<String>, valid_until: i64) -> Self {
        Self {
            endpoint_id: endpoint_id.into(),
            encryption_pubkey: encryption_pubkey.into(),
            valid_until,
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "endpoint_id": self.endpoint_id,
            "encryption_pubkey": self.encryption_pubkey,
            "valid_until": self.valid_until,
        })
    }
}
