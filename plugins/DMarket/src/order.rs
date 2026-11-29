//! DMarket orders: signed wire objects, order rows, the shared order protocol and the buyer-side license inbox.

use dlabs_licensing::canonical::{Canonical, CanonicalError};
use dlabs_licensing::domain_separation::{
    NETWORK_ID, OBJECT_ORDER_ACCEPTED, OBJECT_ORDER_APPROVED, OBJECT_ORDER_REQUEST, OBJECT_PAYMENT_REPORTED, SCHEMA_VERSION,
};
use dlabs_licensing::signed_struct::SignedStruct;
use dlabs_plugin_sdk::capabilities::{db, p2p};
use serde_json::{Map, Value, json};

use crate::catalog::MarketStore;
use dlabs_licensing::license::KIND_LIFETIME;
use crate::inbound::{LICENSE_APP, MSG_LICENSE_BUNDLE};
use crate::db::{int, json as json_col, opt_int, opt_text, text};
use crate::trust::{HostTrust, Trust};
use crate::wire::Fields;

pub const ORDER_APP: &str = "dmarket-order";
pub const MSG_ORDER_REQUEST: &str = "order-request";
pub const MSG_ORDER_ACCEPTED: &str = "order-accepted";
pub const MSG_PAYMENT_REPORTED: &str = "payment-reported";
pub const MSG_ORDER_APPROVED: &str = "order-approved";
pub const MSG_ORDER_STATUS: &str = "order-status";

pub const ROLE_BUYER: &str = "buyer";
pub const ROLE_SELLER: &str = "seller";
pub const VERTICAL_LICENSE: &str = "license";
pub const KIND_SUBSCRIPTION: &str = "subscription";

/// Wide enough for a nervous double click, far narrower than a genuine second purchase.
const DOUBLE_SUBMIT_WINDOW_SECONDS: i64 = 30;

// ==========================================
// STATUS + STATE MACHINE
// ==========================================

pub mod status {
    pub const SUBMITTED: &str = "submitted";
    pub const ACCEPTED: &str = "accepted";
    pub const REJECTED: &str = "rejected";
    pub const CANCELLED: &str = "cancelled";
    pub const PAYMENT_REPORTED: &str = "payment_reported";
    pub const EXPIRED: &str = "expired";
    pub const APPROVED: &str = "approved";
    pub const PAYMENT_PROBLEM: &str = "payment_problem";
    pub const DELIVERED: &str = "delivered";
    pub const SHIPPED: &str = "shipped";
    pub const RECEIVED: &str = "received";
    pub const DISPUTED: &str = "disputed";

    pub const ALL: [&str; 12] = [
        SUBMITTED, ACCEPTED, REJECTED, CANCELLED, PAYMENT_REPORTED, EXPIRED, APPROVED, PAYMENT_PROBLEM, DELIVERED, SHIPPED,
        RECEIVED, DISPUTED,
    ];
}

/// `OrderStateMachine`: shared transitions plus the terminal ones of each vertical.
pub fn transition_allowed(vertical: &str, from: &str, to: &str) -> bool {
    use status::*;
    let shared = match from {
        SUBMITTED => matches!(to, ACCEPTED | REJECTED | CANCELLED),
        ACCEPTED => matches!(to, PAYMENT_REPORTED | EXPIRED),
        PAYMENT_REPORTED => to == PAYMENT_PROBLEM,
        PAYMENT_PROBLEM => to == PAYMENT_REPORTED,
        _ => false,
    };
    if shared {
        return true;
    }
    if vertical == "marketplace" {
        matches!((from, to), (PAYMENT_REPORTED, SHIPPED) | (SHIPPED, RECEIVED | DISPUTED) | (RECEIVED, DISPUTED))
    } else {
        // A free offer (signed price 0) skips accept and payment and goes straight to approved.
        matches!((from, to), (SUBMITTED, APPROVED) | (PAYMENT_REPORTED, APPROVED) | (APPROVED, DELIVERED))
    }
}

fn assert_transition(vertical: &str, from: &str, to: &str) -> Result<(), String> {
    if transition_allowed(vertical, from, to) {
        Ok(())
    } else {
        Err(format!("Illegal order transition {from} -> {to} for vertical {vertical}."))
    }
}

// ==========================================
// WIRE OBJECTS
// ==========================================

/// Where the seller sends replies: this node's endpoint and encryption key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuyerReplyAddress {
    pub endpoint_id: String,
    pub encryption_pubkey: String,
    pub valid_until: i64,
}

impl BuyerReplyAddress {
    pub fn to_array(&self) -> Value {
        json!({ "endpoint_id": self.endpoint_id, "encryption_pubkey": self.encryption_pubkey, "valid_until": self.valid_until })
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self { endpoint_id: f.string("endpoint_id")?, encryption_pubkey: f.string("encryption_pubkey")?, valid_until: f.int("valid_until")? })
    }
}

macro_rules! signed_wire {
    ($ty:ty, $object:expr) => {
        impl SignedStruct for $ty {
            fn object_type(&self) -> &'static str {
                $object
            }

            fn payload(&self) -> Result<Value, CanonicalError> {
                Ok(self.payload_value())
            }
        }

        impl $ty {
            pub fn to_array(&self) -> Value {
                let mut value = self.payload_value();
                value["signature"] = json!(self.signature);
                value
            }

            /// Signs with a hex Ed25519 seed (an unlocked role key).
            pub fn signed_with(mut self, seed_hex: &str) -> Result<Self, String> {
                self.signature = self.sign_with(seed_hex).map_err(|e| e.to_string())?;
                Ok(self)
            }
        }
    };
}

/// Wire object #1: buyer -> seller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRequest {
    pub network_id: String,
    pub order_id: String,
    pub offer_hash: String,
    pub seller_endpoint_id: String,
    pub signer_endpoint_binding_hash: String,
    pub buyer_node_pubkey: String,
    pub requested_product_id: String,
    pub requested_kind: String,
    pub requested_term_days: Option<i64>,
    pub accepted_terms_hash: String,
    pub buyer_reply_address: BuyerReplyAddress,
    pub buyer_note: Option<String>,
    pub created_at: i64,
    pub nonce: String,
    pub signature: String,
    pub schema_version: i64,
}

impl OrderRequest {
    fn payload_value(&self) -> Value {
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
            "buyer_reply_address": self.buyer_reply_address.to_array(),
            "buyer_note": self.buyer_note,
            "created_at": self.created_at,
            "nonce": self.nonce,
        })
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            order_id: f.string("order_id")?,
            offer_hash: f.string("offer_hash")?,
            seller_endpoint_id: f.string("seller_endpoint_id")?,
            signer_endpoint_binding_hash: f.string("signer_endpoint_binding_hash")?,
            buyer_node_pubkey: f.string("buyer_node_pubkey")?,
            requested_product_id: f.string("requested_product_id")?,
            requested_kind: f.string("requested_kind")?,
            requested_term_days: f.opt_int("requested_term_days")?,
            accepted_terms_hash: f.string("accepted_terms_hash")?,
            buyer_reply_address: BuyerReplyAddress::from_array(data.get("buyer_reply_address").unwrap_or(&Value::Null))?,
            buyer_note: f.opt_string("buyer_note")?,
            created_at: f.int("created_at")?,
            nonce: f.string("nonce")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
        })
    }
}
signed_wire!(OrderRequest, OBJECT_ORDER_REQUEST);

/// Wire object #2: seller -> buyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderAccepted {
    pub network_id: String,
    pub order_id: String,
    pub accepted_offer_hash: String,
    pub amount_minor: i64,
    pub currency: String,
    pub payment_deadline: i64,
    pub payment_instructions: String,
    pub signature: String,
    pub schema_version: i64,
}

impl OrderAccepted {
    fn payload_value(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "accepted_offer_hash": self.accepted_offer_hash,
            "amount_minor": self.amount_minor,
            "currency": self.currency,
            "payment_deadline": self.payment_deadline,
            "payment_instructions": self.payment_instructions,
        })
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            order_id: f.string("order_id")?,
            accepted_offer_hash: f.string("accepted_offer_hash")?,
            amount_minor: f.int("amount_minor")?,
            currency: f.string("currency")?,
            payment_deadline: f.int("payment_deadline")?,
            payment_instructions: f.string("payment_instructions")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
        })
    }
}
signed_wire!(OrderAccepted, OBJECT_ORDER_ACCEPTED);

/// Wire object #3: buyer -> seller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentReported {
    pub network_id: String,
    pub order_id: String,
    pub transfer_reference: String,
    pub transfer_time_claimed: i64,
    pub amount_claimed: i64,
    pub proof_blob_id: Option<String>,
    pub signature: String,
    pub schema_version: i64,
    /// The public channel the buyer paid into (`{kind, label}`), hashed only when present.
    pub payment_channel: Option<Value>,
}

impl PaymentReported {
    fn payload_value(&self) -> Value {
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
        Value::Object(base)
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            order_id: f.string("order_id")?,
            transfer_reference: f.string("transfer_reference")?,
            transfer_time_claimed: f.int("transfer_time_claimed")?,
            amount_claimed: f.int("amount_claimed")?,
            proof_blob_id: f.opt_string("proof_blob_id")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
            payment_channel: data.get("payment_channel").filter(|v| v.is_object()).cloned(),
        })
    }
}
signed_wire!(PaymentReported, OBJECT_PAYMENT_REPORTED);

/// Wire object #4: seller -> buyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderApproved {
    pub network_id: String,
    pub order_id: String,
    pub approval_id: String,
    pub license_id: String,
    pub license_event_hash: String,
    pub approved_at: i64,
    pub signature: String,
    pub schema_version: i64,
}

impl OrderApproved {
    fn payload_value(&self) -> Value {
        json!({
            "schema_version": self.schema_version,
            "network_id": self.network_id,
            "order_id": self.order_id,
            "approval_id": self.approval_id,
            "license_id": self.license_id,
            "license_event_hash": self.license_event_hash,
            "approved_at": self.approved_at,
        })
    }

    pub fn from_array(data: &Value) -> Result<Self, String> {
        let f = Fields(data);
        Ok(Self {
            network_id: f.string("network_id")?,
            order_id: f.string("order_id")?,
            approval_id: f.string("approval_id")?,
            license_id: f.string("license_id")?,
            license_event_hash: f.string("license_event_hash")?,
            approved_at: f.int("approved_at")?,
            signature: f.opt_string("signature")?.unwrap_or_default(),
            schema_version: f.int("schema_version")?,
        })
    }
}
signed_wire!(OrderApproved, OBJECT_ORDER_APPROVED);

// ==========================================
// ORDER ROWS
// ==========================================

const ORDER_COLUMNS: &str = "id, order_id, role, vertical, counterparty_endpoint_id, seller_cert_id, status, request_json, \
    accepted_json, payment_reported_json, approved_json, fulfillment_json, receipt_issued_at, license_id, \
    license_event_hash, payment_note, reason_code, created_at, updated_at";

/// One `dmarket_orders` row; one row per order per role on this node.
#[derive(Debug, Clone, PartialEq)]
pub struct OrderRecord {
    pub id: i64,
    pub order_id: String,
    pub role: String,
    pub vertical: String,
    pub counterparty_endpoint_id: Option<String>,
    pub seller_cert_id: Option<String>,
    pub status: String,
    pub request_json: Value,
    pub accepted_json: Value,
    pub payment_reported_json: Value,
    pub approved_json: Value,
    pub fulfillment_json: Value,
    pub receipt_issued_at: Option<i64>,
    pub license_id: Option<String>,
    pub license_event_hash: Option<String>,
    pub payment_note: Option<String>,
    pub reason_code: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl OrderRecord {
    fn from_row(row: &db::DbRow) -> Self {
        Self {
            id: int(row, "id"),
            order_id: text(row, "order_id"),
            role: text(row, "role"),
            // rows written before the vertical column read as license
            vertical: opt_text(row, "vertical").unwrap_or_else(|| VERTICAL_LICENSE.to_string()),
            counterparty_endpoint_id: opt_text(row, "counterparty_endpoint_id"),
            seller_cert_id: opt_text(row, "seller_cert_id"),
            status: text(row, "status"),
            request_json: json_col(row, "request_json"),
            accepted_json: json_col(row, "accepted_json"),
            payment_reported_json: json_col(row, "payment_reported_json"),
            approved_json: json_col(row, "approved_json"),
            fulfillment_json: json_col(row, "fulfillment_json"),
            receipt_issued_at: opt_int(row, "receipt_issued_at"),
            license_id: opt_text(row, "license_id"),
            license_event_hash: opt_text(row, "license_event_hash"),
            payment_note: opt_text(row, "payment_note"),
            reason_code: opt_text(row, "reason_code"),
            created_at: opt_text(row, "created_at"),
            updated_at: opt_text(row, "updated_at"),
        }
    }

    /// The row as the Laravel model serializes it (JSON columns decoded, ISO timestamps).
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "order_id": self.order_id,
            "role": self.role,
            "vertical": self.vertical,
            "counterparty_endpoint_id": self.counterparty_endpoint_id,
            "seller_cert_id": self.seller_cert_id,
            "status": self.status,
            "request_json": self.request_json,
            "accepted_json": self.accepted_json,
            "payment_reported_json": self.payment_reported_json,
            "approved_json": self.approved_json,
            "fulfillment_json": self.fulfillment_json,
            "receipt_issued_at": self.receipt_issued_at,
            "license_id": self.license_id,
            "license_event_hash": self.license_event_hash,
            "payment_note": self.payment_note,
            "reason_code": self.reason_code,
            "created_at": self.created_at.as_deref().map(iso_timestamp),
            "updated_at": self.updated_at.as_deref().map(iso_timestamp),
        })
    }

    /// `OrderRecords::counterpartyOf()`: the stored counterparty, else what the request itself names.
    pub fn counterparty(&self) -> String {
        if let Some(id) = self.counterparty_endpoint_id.as_deref().filter(|id| !id.is_empty()) {
            return id.to_string();
        }
        if self.role == ROLE_BUYER {
            self.request_json.get("seller_endpoint_id").and_then(Value::as_str).unwrap_or_default().to_string()
        } else {
            self.request_json
                .pointer("/buyer_reply_address/endpoint_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        }
    }

    /// Whether an inbound frame really comes from this record's counterparty; `None` is an in-process caller.
    pub fn sent_by_counterparty(&self, sender: Option<&str>) -> bool {
        let Some(sender) = sender else { return true };
        if sender.is_empty() {
            return false;
        }
        self.counterparty() == sender
    }

    pub fn requested_product_id(&self) -> Option<&str> {
        self.request_json.get("requested_product_id").and_then(Value::as_str)
    }
}

fn iso_timestamp(raw: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S")
        .map(|dt| dt.and_utc().format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
        .unwrap_or_else(|_| raw.to_string())
}

fn stamp(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0).unwrap_or_default().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub struct OrderRecords;

impl OrderRecords {
    pub fn find(order_id: &str, role: &str) -> Result<Option<OrderRecord>, String> {
        Ok(db::query(
            &format!("SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE order_id = ? AND role = ? LIMIT 1"),
            &[order_id, role],
        )?
        .first()
        .map(OrderRecord::from_row))
    }

    pub fn require(order_id: &str, role: &str) -> Result<OrderRecord, String> {
        Self::find(order_id, role)?.ok_or_else(|| format!("Order {order_id} ({role}) not found."))
    }

    /// One row per order_id per node (buyer XOR seller).
    pub fn find_any(order_id: &str) -> Result<Option<OrderRecord>, String> {
        Ok(db::query(&format!("SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE order_id = ? LIMIT 1"), &[order_id])?
            .first()
            .map(OrderRecord::from_row))
    }

    /// Buyer orders, newest first.
    pub fn buyer_orders() -> Result<Vec<OrderRecord>, String> {
        Ok(db::query(
            &format!("SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE role = ? ORDER BY created_at DESC, id DESC"),
            &[ROLE_BUYER],
        )?
        .iter()
        .map(OrderRecord::from_row)
        .collect())
    }

    /// Seller orders, newest first.
    pub fn seller_orders() -> Result<Vec<OrderRecord>, String> {
        Ok(db::query(
            &format!("SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE role = ? ORDER BY created_at DESC, id DESC"),
            &[ROLE_SELLER],
        )?
        .iter()
        .map(OrderRecord::from_row)
        .collect())
    }

    /// Latest buyer order of a product that did not end without entitlement (cancelled/rejected/expired excluded).
    pub fn latest_buyer_order_for(product_id: &str) -> Result<Option<OrderRecord>, String> {
        Ok(db::query(
            &format!(
                "SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE role = ? AND status NOT IN (?, ?, ?) \
                 AND json_extract(request_json, '$.requested_product_id') = ? ORDER BY created_at DESC, id DESC LIMIT 1"
            ),
            &[ROLE_BUYER, status::CANCELLED, status::REJECTED, status::EXPIRED, product_id],
        )?
        .first()
        .map(OrderRecord::from_row))
    }

    /// Sets the given columns (JSON values are stored encoded; `null` stores NULL) and bumps `updated_at`.
    pub fn update(record: &OrderRecord, changes: &[(&str, Value)]) -> Result<OrderRecord, String> {
        let mut sets = Vec::new();
        let mut params: Vec<String> = Vec::new();
        for (column, value) in changes {
            sets.push(format!("{column} = NULLIF(?, '')"));
            params.push(match value {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                other => other.to_string(),
            });
        }
        sets.push("updated_at = ?".to_string());
        params.push(crate::db::now_stamp());
        params.push(record.id.to_string());
        let refs: Vec<&str> = params.iter().map(String::as_str).collect();
        db::execute(&format!("UPDATE dmarket_orders SET {} WHERE id = ?", sets.join(", ")), &refs)?;
        Self::find(&record.order_id, &record.role)?.ok_or_else(|| "order vanished after update".to_string())
    }

    #[allow(clippy::too_many_arguments)]
    fn create(
        order_id: &str,
        role: &str,
        vertical: &str,
        counterparty: Option<&str>,
        seller_cert_id: Option<&str>,
        status: &str,
        request: &Value,
        created_at: &str,
    ) -> Result<OrderRecord, String> {
        db::execute(
            "INSERT INTO dmarket_orders (order_id, role, vertical, counterparty_endpoint_id, seller_cert_id, status, request_json, created_at, updated_at) \
             VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), ?, ?, ?, ?)",
            &[
                order_id,
                role,
                vertical,
                counterparty.unwrap_or(""),
                seller_cert_id.unwrap_or(""),
                status,
                &request.to_string(),
                created_at,
                created_at,
            ],
        )?;
        Self::require(order_id, role)
    }
}

// ==========================================
// MESSENGER
// ==========================================

/// Single send path so the known-contact gate lives in one place.
pub struct OrderMessenger;

impl OrderMessenger {
    pub fn assert_known_contact(endpoint_id: &str) -> Result<(), String> {
        let contacts: Value = serde_json::from_str(&p2p::contacts()).unwrap_or(Value::Null);
        let known = contacts
            .as_array()
            .is_some_and(|list| list.iter().any(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(endpoint_id)));
        if known {
            Ok(())
        } else {
            Err(format!("Recipient {endpoint_id} is not a known contact; add the contact before sending an order."))
        }
    }

    pub fn send(recipient: &str, msg_type: &str, order_id: &str, payload: &Value) -> Result<(), String> {
        Self::assert_known_contact(recipient)?;
        p2p::mailbox::send_frame(recipient, ORDER_APP, msg_type, &format!("{order_id}:{msg_type}"), &payload.to_string())
    }

    pub fn send_status_notice(recipient: &str, order_id: &str, status: &str, reason_code: &str, now: i64) -> Result<(), String> {
        Self::send(
            recipient,
            MSG_ORDER_STATUS,
            order_id,
            &json!({ "order_id": order_id, "status": status, "reason_code": reason_code, "at": now }),
        )
    }
}

// ==========================================
// ORDER SERVICE
// ==========================================

/// An unlocked buyer key: public key + hex seed.
#[derive(Debug, Clone)]
pub struct SigningKey {
    pub public_key: String,
    pub seed_hex: String,
}

/// Shared order protocol for both roles; the end of a license transaction belongs to the inbox below.
pub struct OrderService<'a> {
    trust: &'a dyn Trust,
}

impl<'a> OrderService<'a> {
    pub fn new(trust: &'a dyn Trust) -> Self {
        Self { trust }
    }

    pub fn submit(
        &self,
        offer_id: &str,
        offer_hash: Option<&str>,
        requested_term_days: Option<i64>,
        reply_address: BuyerReplyAddress,
        buyer_note: Option<String>,
        key: &SigningKey,
        now: i64,
    ) -> Result<OrderRecord, String> {
        let market = MarketStore::new(self.trust);
        // A hash pins the exact version the buyer saw; without one the current version is used.
        let offer = match offer_hash {
            Some(hash) => {
                let offer = market.verified_offer_by_hash(hash)?.ok_or_else(|| {
                    format!("Offer \"{offer_id}\" not found or not yet verified in MarketStore, or published by more than one seller.")
                })?;
                if offer.offer_id != offer_id {
                    return Err(format!("Offer \"{offer_id}\" not found or not yet verified in MarketStore, or published by more than one seller."));
                }
                offer
            }
            None => market.verified_offer_by_id(offer_id, now)?.ok_or_else(|| {
                format!("Offer \"{offer_id}\" not found or not yet verified in MarketStore, or published by more than one seller.")
            })?,
        };
        let current = market.is_current_offer(&offer, now)?;
        if !offer.is_valid_at(now) || !current {
            return Err(format!(
                "Offer \"{offer_id}\" is not on sale now (expired, withdrawn, replaced by a newer version, or not yet started)."
            ));
        }
        let product = market
            .verified_product(&offer.product_id)?
            .ok_or_else(|| format!("ProductDefinition \"{}\" not found or not verified in MarketStore.", offer.product_id))?;

        let term_days = if offer.kind == KIND_SUBSCRIPTION {
            let Some(days) = requested_term_days else {
                return Err("requestedTermDays is required for offers of kind=subscription.".to_string());
            };
            if let Some(offer_days) = offer.term_days
                && days != offer_days
            {
                return Err(format!("requestedTermDays ({days}) does not match the offer term_days ({offer_days})."));
            }
            if !product.allows_term_days(Some(days)) {
                return Err("requestedTermDays is not in the ProductDefinition allowed_terms_days.".to_string());
            }
            Some(days)
        } else {
            None
        };

        OrderMessenger::assert_known_contact(&offer.seller_endpoint_id)?;

        // a time window, not a permanent ban: ordering the same offer twice is legal, twice within seconds is not
        let offer_hash = offer.offer_hash();
        let duplicate = db::query(
            &format!(
                "SELECT {ORDER_COLUMNS} FROM dmarket_orders WHERE role = ? AND status = ? \
                 AND json_extract(request_json, '$.offer_hash') = ? AND created_at >= ? ORDER BY created_at DESC LIMIT 1"
            ),
            &[ROLE_BUYER, status::SUBMITTED, &offer_hash, &stamp(now - DOUBLE_SUBMIT_WINDOW_SECONDS)],
        )?;
        if let Some(row) = duplicate.first() {
            return Ok(OrderRecord::from_row(row));
        }

        let request = OrderRequest {
            network_id: NETWORK_ID.to_string(),
            order_id: uuid::Uuid::new_v4().to_string(),
            offer_hash,
            seller_endpoint_id: offer.seller_endpoint_id.clone(),
            signer_endpoint_binding_hash: offer.signer_endpoint_binding_hash.clone(),
            buyer_node_pubkey: key.public_key.clone(),
            requested_product_id: offer.product_id.clone(),
            requested_kind: offer.kind.clone(),
            requested_term_days: term_days,
            accepted_terms_hash: product.terms_hash.clone(),
            buyer_reply_address: reply_address,
            buyer_note,
            created_at: now,
            nonce: random_hex(16),
            signature: String::new(),
            schema_version: i64::from(SCHEMA_VERSION),
        }
        .signed_with(&key.seed_hex)?;

        let record = OrderRecords::create(
            &request.order_id,
            ROLE_BUYER,
            VERTICAL_LICENSE,
            Some(&offer.seller_endpoint_id),
            Some(&offer.seller_cert_id),
            status::SUBMITTED,
            &request.to_array(),
            &stamp(now),
        )?;
        OrderMessenger::send(&offer.seller_endpoint_id, MSG_ORDER_REQUEST, &request.order_id, &request.to_array())?;
        Ok(record)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn report_payment(
        &self,
        order_id: &str,
        transfer_reference: &str,
        transfer_time_claimed: i64,
        amount_claimed: i64,
        proof_blob_id: Option<&str>,
        payment_channel: Option<Value>,
        key: &SigningKey,
    ) -> Result<OrderRecord, String> {
        let record = OrderRecords::require(order_id, ROLE_BUYER)?;
        assert_transition(&record.vertical, &record.status, status::PAYMENT_REPORTED)?;
        let network_id = record.request_json.get("network_id").and_then(Value::as_str).unwrap_or(NETWORK_ID).to_string();
        let reported = PaymentReported {
            network_id,
            order_id: order_id.to_string(),
            transfer_reference: transfer_reference.to_string(),
            transfer_time_claimed,
            amount_claimed,
            proof_blob_id: proof_blob_id.map(str::to_string),
            signature: String::new(),
            schema_version: i64::from(SCHEMA_VERSION),
            payment_channel,
        }
        .signed_with(&key.seed_hex)?;
        let record = OrderRecords::update(
            &record,
            &[("status", json!(status::PAYMENT_REPORTED)), ("payment_reported_json", reported.to_array())],
        )?;
        // Every transfer is kept: one order may be paid in parts, and approval adds them up.
        let stamp = crate::db::now_stamp();
        let channel = reported
            .payment_channel
            .as_ref()
            .map(|channel| channel.to_string())
            .unwrap_or_default();
        db::execute(
            "INSERT INTO dmarket_order_payments (order_id, amount_minor, transfer_reference, payment_channel, proof_blob_id, reported_at, created_at) \
             VALUES (?, ?, NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), ?, ?)",
            &[
                order_id,
                &amount_claimed.to_string(),
                transfer_reference,
                &channel,
                proof_blob_id.unwrap_or(""),
                &transfer_time_claimed.to_string(),
                &stamp,
            ],
        )?;
        OrderMessenger::send(&record.counterparty(), MSG_PAYMENT_REPORTED, order_id, &reported.to_array())?;
        Ok(record)
    }

    /// Seller accepts a submitted order: signs `OrderAccepted` with the seller key and sends it.
    pub fn accept(&self, order_id: &str, payment_instructions: &str, payment_deadline: i64, key: &SigningKey, now: i64) -> Result<OrderRecord, String> {
        let record = OrderRecords::require(order_id, ROLE_SELLER)?;
        assert_transition(&record.vertical, &record.status, status::ACCEPTED)?;
        let offer_hash = record.request_json.get("offer_hash").and_then(Value::as_str).unwrap_or_default().to_string();
        let offer = MarketStore::new(self.trust).verified_offer_by_hash(&offer_hash)?;
        let (amount_minor, currency) = offer.map_or((0, "idr".to_string()), |o| (o.amount_minor, o.currency));
        let network_id = record.request_json.get("network_id").and_then(Value::as_str).unwrap_or(NETWORK_ID).to_string();
        let accepted = OrderAccepted {
            network_id,
            order_id: order_id.to_string(),
            accepted_offer_hash: offer_hash,
            amount_minor,
            currency,
            payment_deadline,
            payment_instructions: payment_instructions.to_string(),
            signature: String::new(),
            schema_version: i64::from(SCHEMA_VERSION),
        };
        let accepted = accepted.signed_with(&key.seed_hex)?;
        // Send first: an acceptance the buyer never receives must not show as accepted on this node.
        OrderMessenger::send(&record.counterparty(), MSG_ORDER_ACCEPTED, order_id, &accepted.to_array())?;
        let record = OrderRecords::update(
            &record,
            &[("status", json!(status::ACCEPTED)), ("accepted_json", accepted.to_array())],
        )?;
        let _ = now;
        Ok(record)
    }

    /// Issues the license and approves the order; idempotent once approved or delivered.
    pub fn approve(&self, order_id: &str, cert_id: &str, key: &SigningKey, now: i64) -> Result<(OrderRecord, Value), String> {
        let record = OrderRecords::require(order_id, ROLE_SELLER)?;
        if record.vertical != VERTICAL_LICENSE {
            return Err(format!("Order {order_id} is not a license order; issuing a license does not apply."));
        }
        let market = MarketStore::new(self.trust);
        let offer_hash = record.request_json.get("offer_hash").and_then(Value::as_str).unwrap_or_default().to_string();
        let offer = market
            .verified_offer_by_hash(&offer_hash)?
            .ok_or_else(|| format!("Order {order_id}: the offer it names is not in this node's catalog; issuance is held."))?;
        if offer.seller_cert_id != cert_id {
            return Err(format!(
                "Order {order_id} belongs to seller cert \"{}\" — it cannot be approved with cert \"{cert_id}\".",
                offer.seller_cert_id
            ));
        }
        if record.status == status::APPROVED || record.status == status::DELIVERED {
            return Ok((record, Value::Null));
        }
        assert_transition(&record.vertical, &record.status, status::APPROVED)?;
        // A submitted order may only be approved when the signed offer is free and still on sale.
        if record.status == status::SUBMITTED && !market.is_free_offer(&offer_hash, Some(now))? {
            return Err(format!(
                "Order {order_id} is not for a free offer on sale — accept the order and wait for the payment report first."
            ));
        }
        // A paid order is approved only once the claimed transfers cover the signed amount.
        if offer.amount_minor > 0 && !payments_cover(order_id, offer.amount_minor)? {
            let paid: i64 = crate::db::count(
                "SELECT COALESCE(SUM(amount_minor), 0) FROM dmarket_order_payments WHERE order_id = ?",
                &[order_id],
            )?;
            return Err(format!(
                "Order {order_id}: the claimed payments ({paid}) do not cover the offer amount ({}).",
                offer.amount_minor
            ));
        }
        let kind = record.request_json.get("requested_kind").and_then(Value::as_str).unwrap_or(KIND_LIFETIME).to_string();
        let term = record.request_json.get("requested_term_days").and_then(Value::as_i64);
        let effective_expiry = (kind == KIND_SUBSCRIPTION).then_some(term).flatten().map(|days| now + days * 86400);
        let node = record
            .request_json
            .pointer("/buyer_reply_address/endpoint_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let terms_hash = record
            .request_json
            .get("terms_hash")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let product_id = record.request_json.get("requested_product_id").and_then(Value::as_str).unwrap_or_default().to_string();

        let (event, payload) = crate::issuance::issue(
            key,
            crate::issuance::IssueRequest {
                cert_id,
                product_id: &product_id,
                kind: &kind,
                node_pubkey: &node,
                effective_expiry,
                terms_hash: &terms_hash,
                order_ref_hash: order_id,
            },
            now,
        )?;
        let event_hash = event.event_hash().map_err(|e| e.to_string())?;
        let network_id = record.request_json.get("network_id").and_then(Value::as_str).unwrap_or(NETWORK_ID).to_string();
        let mut approved = OrderApproved {
            network_id,
            order_id: order_id.to_string(),
            approval_id: uuid::Uuid::new_v4().to_string(),
            license_id: payload.license_id.clone(),
            license_event_hash: event_hash.clone(),
            approved_at: now,
            signature: String::new(),
            schema_version: i64::from(SCHEMA_VERSION),
        };
        approved.signature = approved.sign_with(&key.seed_hex).map_err(|e| e.to_string())?;
        let record = OrderRecords::update(
            &record,
            &[
                ("status", json!(status::APPROVED)),
                ("approved_json", approved.to_array()),
                ("license_id", json!(payload.license_id)),
                ("license_event_hash", json!(event_hash)),
            ],
        )?;

        // Upstream records the approval first: an unreachable buyer must still leave an issued license behind,
        // which the resend/ catch-up paths can deliver later.
        let _ = OrderMessenger::send(&node, MSG_ORDER_APPROVED, order_id, &approved.to_array());
        let bundle = crate::issuance::assemble_bundle(key, &event, &payload, cert_id)?;
        let _ = p2p::mailbox::send_frame(&node, LICENSE_APP, MSG_LICENSE_BUNDLE, &event_hash, &bundle.to_string());
        Ok((record, bundle))
    }

    /// Seller closes a submitted order (`rejected`) or an accepted one (`expired`).
    pub fn close(&self, order_id: &str, next: &str, reason_code: &str, now: i64) -> Result<OrderRecord, String> {
        let record = OrderRecords::require(order_id, ROLE_SELLER)?;
        assert_transition(&record.vertical, &record.status, next)?;
        // The notice goes first, for the same reason as `accept`.
        OrderMessenger::send_status_notice(&record.counterparty(), order_id, next, reason_code, now)?;
        let record = OrderRecords::update(&record, &[("status", json!(next)), ("reason_code", json!(reason_code))])?;
        Ok(record)
    }

    /// A local transition with no new buyer signature.
    pub fn cancel(&self, order_id: &str, reason_code: &str, now: i64) -> Result<OrderRecord, String> {
        let record = OrderRecords::require(order_id, ROLE_BUYER)?;
        assert_transition(&record.vertical, &record.status, status::CANCELLED)?;
        let record = OrderRecords::update(&record, &[("status", json!(status::CANCELLED)), ("reason_code", json!(reason_code))])?;
        OrderMessenger::send_status_notice(&record.counterparty(), order_id, status::CANCELLED, reason_code, now)?;
        Ok(record)
    }

    /// Idempotent (mailbox is at-least-once); the receiver decides the vertical, never the message.
    pub fn ingest_incoming_request(&self, request: &Value, sender: Option<&str>) -> Result<(), String> {
        let order_id = request.get("order_id").and_then(Value::as_str).ok_or("order-request without order_id")?;
        // The buyer must speak for the reply address it names, or the order could come from anyone.
        let reply = request.pointer("/buyer_reply_address/endpoint_id").and_then(Value::as_str).unwrap_or_default();
        if let Some(sender) = sender
            && sender != reply
        {
            return Ok(());
        }
        if OrderRecords::find(order_id, ROLE_SELLER)?.is_some() {
            return Ok(());
        }
        let counterparty = request.pointer("/buyer_reply_address/endpoint_id").and_then(Value::as_str);
        // derived locally from the verified catalog, never claimed by the sender
        let seller_cert = match request.get("offer_hash").and_then(Value::as_str).filter(|h| !h.is_empty()) {
            Some(hash) => MarketStore::seller_cert_for_offer_hash(hash)?,
            None => None,
        };
        OrderRecords::create(
            order_id,
            ROLE_SELLER,
            VERTICAL_LICENSE,
            counterparty,
            seller_cert.as_deref(),
            status::SUBMITTED,
            request,
            &crate::db::now_stamp(),
        )?;
        Ok(())
    }

    pub fn ingest_accepted(&self, accepted: &Value, sender: Option<&str>) -> Result<(), String> {
        let order_id = accepted.get("order_id").and_then(Value::as_str).ok_or("order-accepted without order_id")?;
        let Some(record) = OrderRecords::find(order_id, ROLE_BUYER)? else { return Ok(()) };
        if record.status != status::SUBMITTED || !record.sent_by_counterparty(sender) {
            return Ok(());
        }
        OrderRecords::update(&record, &[("status", json!(status::ACCEPTED)), ("accepted_json", accepted.clone())])?;
        Ok(())
    }

    pub fn ingest_payment_reported(&self, reported: &Value, sender: Option<&str>) -> Result<(), String> {
        let order_id = reported.get("order_id").and_then(Value::as_str).ok_or("payment-reported without order_id")?;
        let Some(record) = OrderRecords::find(order_id, ROLE_SELLER)? else { return Ok(()) };
        if record.status != status::ACCEPTED || !record.sent_by_counterparty(sender) {
            return Ok(());
        }
        OrderRecords::update(&record, &[("status", json!(status::PAYMENT_REPORTED)), ("payment_reported_json", reported.clone())])?;
        let stamp = crate::db::now_stamp();
        let amount = reported.get("amount_claimed").and_then(Value::as_i64).unwrap_or(0);
        let channel = reported
            .get("payment_channel")
            .map(|channel| channel.to_string())
            .unwrap_or_default();
        db::execute(
            "INSERT INTO dmarket_order_payments (order_id, amount_minor, transfer_reference, payment_channel, proof_blob_id, reported_at, created_at) \
             VALUES (?, ?, NULLIF(?, ''), NULLIF(?, ''), NULLIF(?, ''), ?, ?)",
            &[
                order_id,
                &amount.to_string(),
                reported.get("transfer_reference").and_then(Value::as_str).unwrap_or(""),
                &channel,
                reported.get("proof_blob_id").and_then(Value::as_str).unwrap_or(""),
                &reported.get("transfer_time_claimed").and_then(Value::as_i64).unwrap_or(0).to_string(),
                &stamp,
            ],
        )?;
        // The proof lives on the buyer's node: ask for it, pinned, so the seller can look at it later.
        if let Some(proof) = reported.get("proof_blob_id").and_then(Value::as_str).filter(|id| !id.is_empty()) {
            crate::blobs::queue_pull(&record.counterparty(), proof);
        }
        Ok(())
    }

    pub fn ingest_status_notice(&self, notice: &Value, sender: Option<&str>) -> Result<(), String> {
        // A notice may only close an order; approval travels as its own signed frame.
        let (Some(order_id), Some(next)) = (
            notice.get("order_id").and_then(Value::as_str),
            notice
                .get("status")
                .and_then(Value::as_str)
                .filter(|s| matches!(*s, status::CANCELLED | status::REJECTED | status::EXPIRED)),
        ) else {
            return Ok(());
        };
        let Some(record) = OrderRecords::find_any(order_id)? else { return Ok(()) };
        if !record.sent_by_counterparty(sender) || !transition_allowed(&record.vertical, &record.status, next) {
            return Ok(());
        }
        let reason = notice.get("reason_code").cloned().unwrap_or(Value::Null);
        OrderRecords::update(&record, &[("status", json!(next)), ("reason_code", reason)])?;
        Ok(())
    }
}

/// Buyer side of the license order: receiving a license needs no issuance classes.
pub struct LicenseOrderInbox;

impl LicenseOrderInbox {
    pub fn ingest_approved(approved: &Value, sender: Option<&str>) -> Result<(), String> {
        let order_id = approved.get("order_id").and_then(Value::as_str).ok_or("order-approved without order_id")?;
        let Some(record) = OrderRecords::find(order_id, ROLE_BUYER)? else { return Ok(()) };
        // A free offer skips accept and payment: its order waits for approval right after submission.
        let state = record.status.as_str();
        let free_from_submitted = state == status::SUBMITTED
            && record
                .request_json
                .get("offer_hash")
                .and_then(Value::as_str)
                .is_some_and(|hash| {
                    MarketStore::new(&HostTrust)
                        .is_free_offer(hash, Some(chrono::Utc::now().timestamp()))
                        .unwrap_or(false)
                });
        if (state != status::PAYMENT_REPORTED && !free_from_submitted) || !record.sent_by_counterparty(sender) {
            return Ok(());
        }
        OrderRecords::update(
            &record,
            &[
                ("status", json!(status::APPROVED)),
                ("approved_json", approved.clone()),
                ("license_id", approved.get("license_id").cloned().unwrap_or(Value::Null)),
                ("license_event_hash", approved.get("license_event_hash").cloned().unwrap_or(Value::Null)),
            ],
        )?;
        Ok(())
    }

    /// After a successful bundle import, via `LicensePayload::order_ref_hash`.
    pub fn mark_delivered(order_id: &str) -> Result<(), String> {
        let Some(record) = OrderRecords::find(order_id, ROLE_BUYER)? else { return Ok(()) };
        if record.status != status::APPROVED {
            return Ok(());
        }
        OrderRecords::update(&record, &[("status", json!(status::DELIVERED))])?;
        Ok(())
    }
}

/// Whether the recorded transfers cover `amount_minor`; a legacy report without rows still counts.
fn payments_cover(order_id: &str, amount_minor: i64) -> Result<bool, String> {
    let rows: i64 = crate::db::count("SELECT COUNT(*) FROM dmarket_order_payments WHERE order_id = ?", &[order_id])?;
    if rows == 0 {
        // Older rows only kept one report; its amount is the whole payment.
        let reported = OrderRecords::find_any(order_id)?
            .and_then(|record| record.payment_reported_json.get("amount_claimed").and_then(Value::as_i64))
            .unwrap_or(0);
        return Ok(reported >= amount_minor);
    }
    let total: i64 = crate::db::count(
        "SELECT COALESCE(SUM(amount_minor), 0) FROM dmarket_order_payments WHERE order_id = ?",
        &[order_id],
    )?;
    Ok(total >= amount_minor)
}

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut buf);
    hex::encode(buf)
}

/// Fields that must merge into `fulfillment_json`, which other writers share.
pub fn merged_fulfillment(record: &OrderRecord, key: &str, value: Value) -> Value {
    let mut map = record.fulfillment_json.as_object().cloned().unwrap_or_else(Map::new);
    map.insert(key.to_string(), value);
    Value::Object(map)
}

/// Public key of a hex seed (tests and fixtures).
pub fn public_key_of(seed_hex: &str) -> Result<String, String> {
    Canonical::keypair_from_seed(seed_hex).map(|(public, _)| public).map_err(|e| e.to_string())
}
