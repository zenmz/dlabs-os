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

    /// Pure decision from an optional cached entitlement and optional trial evaluation.
    pub fn decide(
        &self,
        product_id: &str,
        entitlement: Option<&Entitlement>,
        trial_eval: Option<&TrialEvaluation>,
        allow_trial: bool,
    ) -> LicenseDecision {
        // Any entitlement, in any state, closes the trial path: a revoked license must not earn a fresh trial.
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

        let default_eval = TrialEvaluation::none();
        let trial = trial_eval.unwrap_or(&default_eval);

        if trial.state == TrialState::Active && allow_trial {
            return LicenseDecision {
                product_id: product_id.to_string(),
                status: TrialState::Active.as_str().to_string(),
                allowed: true,
                license_id: None,
                effective_expiry: trial.expires_at,
                reason_code: None,
                trial: Some(trial.to_value()),
            };
        }

        let no_trial = trial.state == TrialState::None;
        LicenseDecision {
            product_id: product_id.to_string(),
            status: if no_trial { EntitlementState::Absent.as_str() } else { trial.state.as_str() }.to_string(),
            allowed: false,
            license_id: None,
            effective_expiry: None,
            reason_code: None,
            trial: (!no_trial).then(|| trial.to_value()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl LicenseService {
    /// Runtime state as-is: reads an existing trial but never starts one.
    pub async fn status(
        &self,
        store: &crate::store::LicenseStore,
        product_id: &str,
    ) -> Result<LicenseDecision, crate::store::LicenseStoreError> {
        self.decide_from_store(store, product_id, false, true).await
    }

    /// Action gate; `allow_trial` lets a trial open the door and starts one if offered.
    pub async fn require(
        &self,
        store: &crate::store::LicenseStore,
        product_id: &str,
        allow_trial: bool,
    ) -> Result<LicenseDecision, crate::store::LicenseStoreError> {
        self.decide_from_store(store, product_id, allow_trial, allow_trial).await
    }

    /// Decision for a package's manifest `license` block (`{product_id, required}`); `None` = the package declares no licensed product.
    pub async fn package_status(
        &self,
        store: &crate::store::LicenseStore,
        license_manifest: Option<&serde_json::Value>,
    ) -> Result<Option<LicenseDecision>, crate::store::LicenseStoreError> {
        let Some(license) = license_manifest else {
            return Ok(None);
        };
        let required = license.get("required").and_then(serde_json::Value::as_bool).unwrap_or(false);
        match license.get("product_id").and_then(serde_json::Value::as_str).filter(|id| !id.is_empty()) {
            Some(product_id) => self.status(store, product_id).await.map(Some),
            None if required => Ok(Some(LicenseDecision {
                reason_code: Some("manifest-tanpa-product-id".to_string()),
                ..LicenseDecision::absent(String::new())
            })),
            None => Ok(None),
        }
    }

    async fn decide_from_store(
        &self,
        store: &crate::store::LicenseStore,
        product_id: &str,
        start_trial: bool,
        allow_trial: bool,
    ) -> Result<LicenseDecision, crate::store::LicenseStoreError> {
        if let Some(record) = store.entitlement_for(product_id).await? {
            let entitlement = record.to_entitlement()?;
            return Ok(self.decide(product_id, Some(&entitlement), None, allow_trial));
        }

        let trial = if start_trial {
            self.trial_service.start_if_eligible(store, product_id, None).await?
        } else {
            self.trial_service.evaluate(store, product_id).await?
        };

        Ok(self.decide(product_id, None, Some(&trial), allow_trial))
    }
}
