use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Runtime license decision matching `App\Licensing\Runtime\LicenseDecision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseDecision {
    pub product_id: String,
    pub status: String,
    pub allowed: bool,
    pub license_id: Option<String>,
    pub effective_expiry: Option<i64>,
    pub reason_code: Option<String>,
    pub trial: Option<Value>,
}

impl LicenseDecision {
    pub fn absent(product_id: String) -> Self {
        Self {
            product_id,
            status: "absent".to_string(),
            allowed: false,
            license_id: None,
            effective_expiry: None,
            reason_code: None,
            trial: None,
        }
    }
}
