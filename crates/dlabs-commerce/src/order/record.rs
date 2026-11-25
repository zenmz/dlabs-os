use super::status::OrderStatus;
use super::vertical::OrderVertical;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Order model matching `dmarket_orders` table and `App\Commerce\Order\Models\OrderRecord`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderRecord {
    pub id: Option<i64>,
    pub order_id: String,
    pub role: String, // "buyer" | "seller"
    pub vertical: String, // "license" | "marketplace"
    pub status: String,
    pub counterparty_endpoint_id: Option<String>,
    pub seller_cert_id: Option<String>,
    pub request_json: Value,
    pub accepted_json: Option<Value>,
    pub payment_reported_json: Option<Value>,
    pub approved_json: Option<Value>,
    pub fulfillment_json: Option<Value>,
    pub receipt_issued_at: Option<i64>,
    pub license_id: Option<String>,
    pub license_event_hash: Option<String>,
    pub payment_note: Option<String>,
    pub reason_code: Option<String>,
    pub created_at: Option<i64>,
    pub updated_at: Option<i64>,
}

impl OrderRecord {
    pub fn new_submitted_buyer(
        order_id: impl Into<String>,
        seller_endpoint_id: impl Into<String>,
        request_json: Value,
        now: i64,
    ) -> Self {
        Self {
            id: None,
            order_id: order_id.into(),
            role: "buyer".to_string(),
            vertical: "license".to_string(),
            status: OrderStatus::Submitted.as_str().to_string(),
            counterparty_endpoint_id: Some(seller_endpoint_id.into()),
            seller_cert_id: None,
            request_json,
            accepted_json: None,
            payment_reported_json: None,
            approved_json: None,
            fulfillment_json: None,
            receipt_issued_at: None,
            license_id: None,
            license_event_hash: None,
            payment_note: None,
            reason_code: None,
            created_at: Some(now),
            updated_at: Some(now),
        }
    }

    pub fn status_enum(&self) -> Option<OrderStatus> {
        OrderStatus::from_str_lossy(&self.status)
    }

    pub fn vertical_enum(&self) -> OrderVertical {
        OrderVertical::from_str_lossy(&self.vertical)
    }
}
