use super::decision::LicenseDecision;
use super::trial::{TrialEvaluation, TrialService, TrialState};
use crate::license::{Entitlement, EntitlementState};

/// License service matching `App\Licensing\Runtime\LicenseService`.
pub struct LicenseService {
    trial_service: TrialService,
}

impl LicenseService {
    pub fn new(trial_service: TrialService) -> Self {
        Self { trial_service }
    }

    pub fn trial_service(&self) -> &TrialService {
        &self.trial_service
    }

    /// Evaluates decision given optional cached entitlement and optional trial evaluation.
    pub fn decide(
        &self,
        product_id: &str,
        entitlement: Option<&Entitlement>,
        trial_eval: Option<&TrialEvaluation>,
        allow_trial: bool,
    ) -> LicenseDecision {
        // Any entitlement in any state closes the trial path
        if let Some(ent) = entitlement {
            return LicenseDecision {
                product_id: product_id.to_string(),
                status: ent.state.as_str().to_string(),
                allowed: ent.state == EntitlementState::Active,
                license_id: ent.license_id.clone(),
                effective_expiry: ent.effective_expiry,
                reason_code: ent.reason_code.clone(),
                trial: None,
            };
        }

        let default_eval = TrialEvaluation {
            state: TrialState::None,
            started_at: None,
            expires_at: None,
            clock_suspicious: false,
        };
        let trial = trial_eval.unwrap_or(&default_eval);

        if trial.state == TrialState::Active && allow_trial {
            LicenseDecision {
                product_id: product_id.to_string(),
                status: TrialState::Active.as_str().to_string(),
                allowed: true,
                license_id: None,
                effective_expiry: trial.expires_at,
                reason_code: None,
                trial: Some(trial.to_value()),
            }
        } else {
            let status = if trial.state == TrialState::None {
                "absent".to_string()
            } else {
                trial.state.as_str().to_string()
            };
            let trial_val = if trial.state == TrialState::None {
                None
            } else {
                Some(trial.to_value())
            };
            LicenseDecision {
                product_id: product_id.to_string(),
                status,
                allowed: false,
                license_id: None,
                effective_expiry: None,
                reason_code: None,
                trial: trial_val,
            }
        }
    }
}
