use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntitlementState {
    Absent,
    Active,
    Expired,
    Revoked,
    Quarantined,
}

impl EntitlementState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Active => "active",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::Quarantined => "quarantined",
        }
    }

    /// `EntitlementState::from()`; `None` for a value PHP would reject.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "absent" => Some(Self::Absent),
            "active" => Some(Self::Active),
            "expired" => Some(Self::Expired),
            "revoked" => Some(Self::Revoked),
            "quarantined" => Some(Self::Quarantined),
            _ => None,
        }
    }
}

/// Final folded entitlement state matching `App\Licensing\License\Entitlement`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entitlement {
    pub state: EntitlementState,
    pub license_id: Option<String>,
    pub product_id: Option<String>,
    pub kind: Option<String>,
    pub node_pubkey: Option<String>,
    pub effective_expiry: Option<i64>,
    pub reason_code: Option<String>,
}

impl Entitlement {
    pub const REASON_REVOKED_FEED_ONLY: &str = "revoked-feed-only";

    pub fn absent() -> Self {
        Self {
            state: EntitlementState::Absent,
            license_id: None,
            product_id: None,
            kind: None,
            node_pubkey: None,
            effective_expiry: None,
            reason_code: None,
        }
    }

    pub fn active(
        license_id: String,
        product_id: String,
        kind: String,
        node_pubkey: Option<String>,
        effective_expiry: Option<i64>,
    ) -> Self {
        Self {
            state: EntitlementState::Active,
            license_id: Some(license_id),
            product_id: Some(product_id),
            kind: Some(kind),
            node_pubkey,
            effective_expiry,
            reason_code: None,
        }
    }

    pub fn expired(
        license_id: String,
        product_id: String,
        node_pubkey: Option<String>,
        effective_expiry: Option<i64>,
    ) -> Self {
        Self {
            state: EntitlementState::Expired,
            license_id: Some(license_id),
            product_id: Some(product_id),
            kind: Some("subscription".to_string()),
            node_pubkey,
            effective_expiry,
            reason_code: None,
        }
    }

    pub fn revoked(license_id: String, product_id: String, reason_code: Option<String>) -> Self {
        Self {
            state: EntitlementState::Revoked,
            license_id: Some(license_id),
            product_id: Some(product_id),
            kind: None,
            node_pubkey: None,
            effective_expiry: None,
            reason_code,
        }
    }

    pub fn quarantined(license_id: String, product_id: String) -> Self {
        Self {
            state: EntitlementState::Quarantined,
            license_id: Some(license_id),
            product_id: Some(product_id),
            kind: None,
            node_pubkey: None,
            effective_expiry: None,
            reason_code: Some("license-level-fork".to_string()),
        }
    }

    pub fn is_active(&self) -> bool {
        self.state == EntitlementState::Active
    }

    pub fn is_valid_for_node(&self, actual_node_pubkey: &str) -> bool {
        if !self.is_active() {
            return false;
        }
        match &self.node_pubkey {
            Some(npk) => npk == actual_node_pubkey,
            None => true,
        }
    }
}
