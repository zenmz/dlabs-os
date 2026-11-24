use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MODE_NONE: &str = "none";
pub const MODE_FROM_ISSUE_COUNTER: &str = "from_issue_counter";
pub const MODE_ALL: &str = "all";

/// Reseller cascade revoke payload matching `App\Licensing\Governance\CascadeRevoke`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CascadeRevoke {
    pub reseller_cert_id: String,
    pub mode: String,
    pub from_issue_counter: Option<u64>,
    pub product_scope: Option<Vec<String>>,
    pub effective_at: i64,
    pub reason_code: String,
}

impl CascadeRevoke {
    pub fn applies_to(&self, issue_counter: u64) -> bool {
        match self.mode.as_str() {
            MODE_NONE => false,
            MODE_ALL => true,
            MODE_FROM_ISSUE_COUNTER => match self.from_issue_counter {
                Some(cutoff) => issue_counter >= cutoff,
                None => false,
            },
            _ => false,
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "reseller_cert_id": self.reseller_cert_id,
            "mode": self.mode,
            "from_issue_counter": self.from_issue_counter,
            "product_scope": self.product_scope,
            "effective_at": self.effective_at,
            "reason_code": self.reason_code,
        })
    }
}
