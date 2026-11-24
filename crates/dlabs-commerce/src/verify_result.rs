use serde::{Deserialize, Serialize};

/// Non-throwing verification result matching `App\Commerce\VerifyResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyResult {
    pub valid: bool,
    pub reason: Option<String>,
    pub missing_refs: Option<Vec<String>>,
}

impl VerifyResult {
    pub fn ok() -> Self {
        Self {
            valid: true,
            reason: None,
            missing_refs: None,
        }
    }

    pub fn invalid(reason: impl Into<String>) -> Self {
        Self {
            valid: false,
            reason: Some(reason.into()),
            missing_refs: None,
        }
    }

    pub fn missing(refs: Vec<String>, reason: impl Into<String>) -> Self {
        Self {
            valid: false,
            reason: Some(reason.into()),
            missing_refs: Some(refs),
        }
    }

    pub fn is_missing(&self) -> bool {
        self.missing_refs.is_some()
    }
}
