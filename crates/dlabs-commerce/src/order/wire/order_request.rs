use crate::order::reply_address::BuyerReplyAddress;
use dlabs_licensing::canonical::CanonicalError;
use dlabs_licensing::domain_separation;
use dlabs_licensing::signed_struct::SignedStruct;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Wire object #1: buyer requests an offer matching `App\Plugins\DMarket\Order\OrderRequest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderRequest {
    pub network_id: String,
    pub order_id: String,
    pub offer_hash: String,
    pub seller_endpoint_id: String,
    pub signer_endpoint_binding_hash: Option<String>,
    pub buyer_node_pubkey: String,
    pub requested_product_id: String,
    pub requested_kind: String,
    pub requested_term_days: Option<i64>,
    pub accepted_terms_hash: String,
    pub buyer_reply_address: BuyerReplyAddress,
    pub buyer_note: Option<String>,
    pub created_at: i64,
    pub nonce: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

fn default_schema_version() -> u32 {
    domain_separation::SCHEMA_VERSION
}

impl SignedStruct for OrderRequest {
    fn object_type(&self) -> &'static str {
        domain_separation::OBJECT_ORDER_REQUEST
    }

    fn payload(&self) -> Result<Value, CanonicalError> {
        Ok(json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "offer_hash": self.offer_hash,
            "seller_endpoint_id": self.seller_endpoint_id,
            "signer_endpoint_binding_hash": self.signer_endpoint_binding_hash,
            "buyer_node_pubkey": self.buyer_node_pubkey,
            "requested_product_id": self.requested_product_id,
            "requested_kind": self.requested_kind,
            "requested_term_days": self.requested_term_days,
            "accepted_terms_hash": self.accepted_terms_hash,
            "buyer_reply_address": self.buyer_reply_address.to_value(),
            "buyer_note": self.buyer_note,
            "created_at": self.created_at,
            "nonce": self.nonce,
        }))
    }
}

impl OrderRequest {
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
