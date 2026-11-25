use serde::{Deserialize, Serialize};

/// Order status enum matching `App\Commerce\Order\OrderStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Submitted,
    Accepted,
    Rejected,
    Cancelled,
    PaymentReported,
    Expired,
    Approved,
    PaymentProblem,
    Delivered,
    Shipped,
    Received,
    Disputed,
}

impl OrderStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::PaymentReported => "payment_reported",
            Self::Expired => "expired",
            Self::Approved => "approved",
            Self::PaymentProblem => "payment_problem",
            Self::Delivered => "delivered",
            Self::Shipped => "shipped",
            Self::Received => "received",
            Self::Disputed => "disputed",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s {
            "submitted" => Some(Self::Submitted),
            "accepted" => Some(Self::Accepted),
            "rejected" => Some(Self::Rejected),
            "cancelled" => Some(Self::Cancelled),
            "payment_reported" => Some(Self::PaymentReported),
            "expired" => Some(Self::Expired),
            "approved" => Some(Self::Approved),
            "payment_problem" => Some(Self::PaymentProblem),
            "delivered" => Some(Self::Delivered),
            "shipped" => Some(Self::Shipped),
            "received" => Some(Self::Received),
            "disputed" => Some(Self::Disputed),
            _ => None,
        }
    }
}
