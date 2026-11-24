use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const REASON_PREPAID_CREDIT: &str = "prepaid-credit";
pub const REASON_CORRECTION: &str = "correction";
pub const REASON_PROMOTION: &str = "promotion";

/// Quota topup payload matching `App\Licensing\Governance\QuotaTopup`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaTopup {
    pub topup_id: String,
    pub reseller_cert_id: String,
    pub additional_quota: i64,
    pub issued_at: i64,
    pub reason_code: String,
}

impl QuotaTopup {
    pub fn to_value(&self) -> Value {
        json!({
            "topup_id": self.topup_id,
            "reseller_cert_id": self.reseller_cert_id,
            "additional_quota": self.additional_quota,
            "issued_at": self.issued_at,
            "reason_code": self.reason_code,
        })
    }
}
