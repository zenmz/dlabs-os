use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::governance::AuthorityEvent;
use crate::license::{IssuerEvent, LicenseBundle, LicensePayload};
use crate::store::authority_ingest::AuthorityIngestPipeline;
use crate::store::entitlement_cache_updater::{EntitlementCacheUpdater, EntitlementRecompute};
use crate::store::ingest_result::IngestOutcome;
use crate::store::license_ingest::LicenseIngestPipeline;
use crate::store::license_store::LicenseStoreError;
use crate::store::root_policy_store::RootPolicyStore;

#[derive(Debug, thiserror::Error)]
pub enum BundleImportError {
    #[error("{0}")]
    Rejected(String),
    #[error(transparent)]
    Store(#[from] LicenseStoreError),
}

/// Core half of DMarket's `LicenseBundleImporter`: replays a bundle fully offline through the ingest pipelines.
/// The private payload vault belongs to the caller, which passes every payload it already holds for the license.
#[derive(Debug, Clone)]
pub struct LicenseBundleImporter {
    authority: AuthorityIngestPipeline,
    issuer: LicenseIngestPipeline,
    cache: EntitlementCacheUpdater,
}

impl LicenseBundleImporter {
    pub fn new(pool: SqlitePool, root_policies: RootPolicyStore) -> Self {
        Self {
            authority: AuthorityIngestPipeline::new(pool.clone(), root_policies),
            issuer: LicenseIngestPipeline::new(pool.clone()),
            cache: EntitlementCacheUpdater::new(pool),
        }
    }

    pub async fn import(
        &self,
        bundle: &LicenseBundle,
        held_payloads: &[LicensePayload],
        now: i64,
    ) -> Result<EntitlementRecompute, BundleImportError> {
        // governance first: the cert lookup needs it before any IssuerEvent can verify
        for event in bundle.relevant_governance_events.iter().chain(&bundle.authorization_objects) {
            self.ingest_authority(event).await?;
        }

        let mut events: Vec<&IssuerEvent> = bundle.prior_events.iter().chain(std::iter::once(&bundle.event)).collect();
        events.sort_by_key(|event| event.sequence);
        for event in events {
            let result = self.issuer.ingest(event).await?;
            let hash = event.event_hash().unwrap_or_default();
            let reason = result.reason.unwrap_or_default();
            match result.outcome {
                IngestOutcome::Invalid => {
                    return Err(BundleImportError::Rejected(format!(
                        "LicenseBundle import failed: IssuerEvent {hash} invalid — {reason}"
                    )));
                }
                IngestOutcome::Quarantined => {
                    return Err(BundleImportError::Rejected(format!(
                        "LicenseBundle import failed: IssuerEvent {hash} quarantined (bundle is not self-contained) — {reason}"
                    )));
                }
                IngestOutcome::Valid | IngestOutcome::Duplicate => {}
            }
        }

        let mut payloads: HashMap<String, LicensePayload> = HashMap::new();
        for payload in held_payloads.iter().chain(std::iter::once(&bundle.payload)) {
            if payload.license_id != bundle.payload.license_id {
                continue;
            }
            let commitment = payload.commitment().map_err(|e| BundleImportError::Rejected(e.to_string()))?;
            payloads.insert(commitment, payload.clone());
        }

        Ok(self.cache.recompute(&bundle.payload.license_id, &payloads, now).await?)
    }

    async fn ingest_authority(&self, event: &AuthorityEvent) -> Result<(), BundleImportError> {
        let result = self.authority.ingest(event).await?;
        let hash = event.event_hash().unwrap_or_default();
        let reason = result.reason.unwrap_or_default();
        match result.outcome {
            IngestOutcome::Invalid => Err(BundleImportError::Rejected(format!(
                "LicenseBundle import failed: AuthorityEvent {hash} invalid — {reason}"
            ))),
            IngestOutcome::Quarantined => Err(BundleImportError::Rejected(format!(
                "LicenseBundle import failed: AuthorityEvent {hash} quarantined — {reason}"
            ))),
            IngestOutcome::Valid | IngestOutcome::Duplicate => Ok(()),
        }
    }
}
