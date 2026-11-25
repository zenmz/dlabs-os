//! DMarket Orders: Order wire structs, lifecycle state machine, and persistence.

use dlabs_licensing::canonical::Canonical;
use dlabs_licensing::domain_separation::{
    NETWORK_ID, OBJECT_ORDER_ACCEPTED, OBJECT_ORDER_APPROVED, OBJECT_ORDER_REQUEST,
    OBJECT_PAYMENT_REPORTED, SCHEMA_VERSION, TAG,
};
use dlabs_plugin_sdk::capabilities::db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// ==========================================
// WIRE OBJECTS
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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

/// Wire object #1: OrderRequest (Buyer -> Seller)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrderRequest {
    pub network_id: String,
    pub order_id: String,
    pub offer_hash: String,
    pub seller_endpoint_id: String,
    pub signer_endpoint_binding_hash: Option<String>,
    pub buyer_node_pubkey: String,
    pub requested_product_id: String,
    pub requested_kind: String,
    pub requested_term_days: Option<u32>,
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
    SCHEMA_VERSION
}

impl OrderRequest {
    pub fn payload(&self) -> Value {
        json!({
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
        })
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_ORDER_REQUEST, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

/// Wire object #2: OrderAccepted (Seller -> Buyer)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrderAccepted {
    pub network_id: String,
    pub order_id: String,
    pub offer_hash: String,
    pub payment_amount_minor: u64,
    pub payment_currency: String,
    pub payment_due_at: i64,
    pub payment_instructions: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

impl OrderAccepted {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "offer_hash": self.offer_hash,
            "payment_amount_minor": self.payment_amount_minor,
            "payment_currency": self.payment_currency,
            "payment_due_at": self.payment_due_at,
            "payment_instructions": self.payment_instructions,
        })
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_ORDER_ACCEPTED, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

/// Wire object #3: PaymentReported (Buyer -> Seller)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PaymentReported {
    pub network_id: String,
    pub order_id: String,
    pub transfer_reference: String,
    pub transfer_time_claimed: i64,
    pub amount_claimed: u64,
    pub proof_blob_id: Option<String>,
    pub reported_at: i64,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

impl PaymentReported {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "transfer_reference": self.transfer_reference,
            "transfer_time_claimed": self.transfer_time_claimed,
            "amount_claimed": self.amount_claimed,
            "proof_blob_id": self.proof_blob_id,
            "reported_at": self.reported_at,
        })
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_PAYMENT_REPORTED, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

/// Wire object #4: OrderApproved (Seller -> Buyer)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OrderApproved {
    pub network_id: String,
    pub order_id: String,
    pub license_id: String,
    pub license_event_hash: String,
    pub approved_at: i64,
    #[serde(default)]
    pub signature: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
}

impl OrderApproved {
    pub fn payload(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "license_id": self.license_id,
            "license_event_hash": self.license_event_hash,
            "approved_at": self.approved_at,
        })
    }

    pub fn signing_bytes(&self) -> Result<Vec<u8>, String> {
        Canonical::signing_bytes(TAG, OBJECT_ORDER_APPROVED, &self.payload()).map_err(|e| e.to_string())
    }

    pub fn sign(&mut self, seed_hex: &str) -> Result<(), String> {
        let bytes = self.signing_bytes()?;
        self.signature = Canonical::sign(&bytes, seed_hex).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn verify_signature(&self, public_key_hex: &str) -> bool {
        if self.signature.is_empty() {
            return false;
        }
        match self.signing_bytes() {
            Ok(bytes) => Canonical::verify(&bytes, &self.signature, public_key_hex),
            Err(_) => false,
        }
    }
}

// ==========================================
// ORDER SERVICE
// ==========================================
pub struct OrderService;

impl OrderService {
    pub fn list_buyer_orders() -> Result<Vec<Value>, String> {
        let rows = db::query(
            "SELECT id, order_id, role, vertical, counterparty_endpoint_id, seller_cert_id, status, \
                    request_json, accepted_json, payment_reported_json, approved_json, fulfillment_json, \
                    receipt_issued_at, license_id, license_event_hash, payment_note, reason_code, created_at, updated_at \
             FROM dmarket_orders WHERE role = 'buyer' ORDER BY id DESC",
            &[],
        ).map_err(|e| e.to_string())?;

        let mut list = Vec::new();
        for r in rows {
            let id: i64 = r.get("id").and_then(|v| v.parse().ok()).unwrap_or(0);
            let order_id = r.get("order_id").unwrap_or("");
            let role = r.get("role").unwrap_or("buyer");
            let status = r.get("status").unwrap_or("requested");
            let req_json = r.get("request_json").and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
            let accepted_json = r.get("accepted_json").and_then(|s| serde_json::from_str::<Value>(s).ok());
            let payment_json = r.get("payment_reported_json").and_then(|s| serde_json::from_str::<Value>(s).ok());
            let approved_json = r.get("approved_json").and_then(|s| serde_json::from_str::<Value>(s).ok());
            let created_at = r.get("created_at").map(|s| s.to_string());
            let updated_at = r.get("updated_at").map(|s| s.to_string());

            list.push(json!({
                "id": id,
                "order_id": order_id,
                "role": role,
                "vertical": r.get("vertical").unwrap_or("license"),
                "status": status,
                "counterparty_endpoint_id": r.get("counterparty_endpoint_id"),
                "seller_cert_id": r.get("seller_cert_id"),
                "request_json": req_json,
                "accepted_json": accepted_json,
                "payment_reported_json": payment_json,
                "approved_json": approved_json,
                "license_id": r.get("license_id"),
                "license_event_hash": r.get("license_event_hash"),
                "created_at": created_at,
                "updated_at": updated_at,
            }));
        }

        Ok(list)
    }

    pub fn submit(
        offer_id: &str,
        requested_term_days: Option<u32>,
        buyer_reply_address: BuyerReplyAddress,
        buyer_note: Option<String>,
        buyer_seed_hex: &str,
        now: i64,
    ) -> Result<Value, String> {
        let (buyer_pubkey, _) = Canonical::keypair_from_seed(buyer_seed_hex).map_err(|e| e.to_string())?;

        // Find offer
        let rows = db::query(
            "SELECT o.content_hash, o.product_id, o.kind, p.terms_hash, o.seller_endpoint_id, o.seller_cert_id, o.signer_endpoint_binding_hash \
             FROM dmarket_catalog_offers o \
             JOIN dmarket_catalog_products p ON o.product_id = p.product_id \
             WHERE o.offer_id = ? AND o.verify_status = 'valid'",
            &[offer_id],
        ).map_err(|e| e.to_string())?;

        let row = rows.first().ok_or_else(|| "Offer not found or not verified".to_string())?;
        let offer_hash = row.get("content_hash").unwrap_or("");
        let product_id = row.get("product_id").unwrap_or("");
        let kind = row.get("kind").unwrap_or("lifetime");
        let terms_hash = row.get("terms_hash").unwrap_or("");
        let seller_endpoint_id = row.get("seller_endpoint_id").unwrap_or("");
        let seller_cert_id = row.get("seller_cert_id").unwrap_or("");
        let binding_hash = row.get("signer_endpoint_binding_hash").map(|s| s.to_string());

        let order_id = format!("order-{}", uuid::Uuid::new_v4());
        let nonce = format!("nonce-{}", uuid::Uuid::new_v4());

        let mut req = OrderRequest {
            network_id: NETWORK_ID.to_string(),
            order_id: order_id.clone(),
            offer_hash: offer_hash.to_string(),
            seller_endpoint_id: seller_endpoint_id.to_string(),
            signer_endpoint_binding_hash: binding_hash,
            buyer_node_pubkey: buyer_pubkey,
            requested_product_id: product_id.to_string(),
            requested_kind: kind.to_string(),
            requested_term_days,
            accepted_terms_hash: terms_hash.to_string(),
            buyer_reply_address: buyer_reply_address.clone(),
            buyer_note,
            created_at: now,
            nonce,
            signature: String::new(),
            schema_version: SCHEMA_VERSION,
        };

        req.sign(buyer_seed_hex)?;

        let req_json = serde_json::to_string(&req.payload()).map_err(|e| e.to_string())?;
        let now_str = chrono::Utc::now().to_rfc3339();

        db::execute(
            "INSERT INTO dmarket_orders \
             (order_id, role, vertical, counterparty_endpoint_id, seller_cert_id, status, request_json, created_at, updated_at) \
             VALUES (?, 'buyer', 'license', ?, ?, 'requested', ?, ?, ?)",
            &[&order_id, seller_endpoint_id, seller_cert_id, &req_json, &now_str, &now_str],
        ).map_err(|e| e.to_string())?;

        // Send P2P mailbox message to seller
        let p2p_payload = json!({
            "type": "order_request",
            "order": req,
        });
        let msg_bytes = serde_json::to_vec(&p2p_payload).unwrap_or_default();
        let _ = dlabs_plugin_sdk::capabilities::p2p::mailbox::send(seller_endpoint_id, "dmarket:order", &msg_bytes);

        Ok(json!({
            "order_id": order_id,
            "role": "buyer",
            "status": "requested",
            "request_json": req.payload(),
            "created_at": now_str,
        }))
    }

    pub fn report_payment(
        order_id: &str,
        transfer_reference: &str,
        transfer_time_claimed: i64,
        amount_claimed: u64,
        proof_blob_id: Option<String>,
        buyer_seed_hex: &str,
        now: i64,
    ) -> Result<Value, String> {
        let rows = db::query(
            "SELECT id, status, counterparty_endpoint_id, request_json, accepted_json \
             FROM dmarket_orders WHERE order_id = ? AND role = 'buyer'",
            &[order_id],
        ).map_err(|e| e.to_string())?;

        let row = rows.first().ok_or_else(|| "Order not found".to_string())?;
        let seller_ep = row.get("counterparty_endpoint_id").unwrap_or("");

        let mut p_rep = PaymentReported {
            network_id: NETWORK_ID.to_string(),
            order_id: order_id.to_string(),
            transfer_reference: transfer_reference.to_string(),
            transfer_time_claimed,
            amount_claimed,
            proof_blob_id,
            reported_at: now,
            signature: String::new(),
            schema_version: SCHEMA_VERSION,
        };

        p_rep.sign(buyer_seed_hex)?;

        let prep_json = serde_json::to_string(&p_rep.payload()).map_err(|e| e.to_string())?;
        let now_str = chrono::Utc::now().to_rfc3339();

        db::execute(
            "UPDATE dmarket_orders SET status = 'payment_reported', payment_reported_json = ?, updated_at = ? \
             WHERE order_id = ? AND role = 'buyer'",
            &[&prep_json, &now_str, order_id],
        ).map_err(|e| e.to_string())?;

        let p2p_payload = json!({
            "type": "payment_reported",
            "payment": p_rep,
        });
        let msg_bytes = serde_json::to_vec(&p2p_payload).unwrap_or_default();
        let _ = dlabs_plugin_sdk::capabilities::p2p::mailbox::send(seller_ep, "dmarket:order", &msg_bytes);

        Ok(json!({
            "order_id": order_id,
            "status": "payment_reported",
            "payment_reported_json": p_rep.payload(),
            "updated_at": now_str,
        }))
    }

    pub fn cancel(order_id: &str, reason_code: &str, _now: i64) -> Result<Value, String> {
        let now_str = chrono::Utc::now().to_rfc3339();
        db::execute(
            "UPDATE dmarket_orders SET status = 'cancelled', reason_code = ?, updated_at = ? \
             WHERE order_id = ? AND role = 'buyer'",
            &[reason_code, &now_str, order_id],
        ).map_err(|e| e.to_string())?;

        Ok(json!({
            "order_id": order_id,
            "status": "cancelled",
            "reason_code": reason_code,
            "updated_at": now_str,
        }))
    }
}
