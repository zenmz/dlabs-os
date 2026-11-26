use sqlx::SqlitePool;

use crate::domain_separation::{NETWORK_ID, SCHEMA_VERSION};
use crate::governance::{ACTION_QUOTA_TOPUP, QuotaTopup};
use crate::license::{ACTION_ISSUE, IssuerEvent};
use crate::store::cert_store::CertStore;
use crate::store::ingest_result::IngestResult;
use crate::store::license_store::{
    LicenseStoreError, STATUS_QUARANTINED, STATUS_VALID, eloquent_now, issuer_event_from_row,
};
use crate::store::stored_cert::StoredCert;
use crate::verifier::{ChainVerifier, QuotaVerifier};

/// Ingests the LicenseChain forest matching `App\Licensing\Store\LicenseIngestPipeline`; fork detection never changes status here.
#[derive(Debug, Clone)]
pub struct LicenseIngestPipeline {
    pool: SqlitePool,
    certs: CertStore,
}

impl LicenseIngestPipeline {
    pub fn new(pool: SqlitePool) -> Self {
        Self { certs: CertStore::new(pool.clone()), pool }
    }

    pub async fn ingest(&self, event: &IssuerEvent) -> Result<IngestResult, LicenseStoreError> {
        if event.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("Unknown network_id"));
        }
        if event.schema_version != i64::from(SCHEMA_VERSION) {
            return Ok(IngestResult::invalid("Unknown schema_version"));
        }

        let event_hash = event.event_hash().map_err(|e| LicenseStoreError::Corrupt(e.to_string()))?;
        let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM license_issuer_events WHERE event_hash = ?")
            .bind(&event_hash)
            .fetch_one(&self.pool)
            .await?;
        if exists > 0 {
            return Ok(IngestResult::duplicate(event_hash));
        }

        let Some(cert) = self.certs.resolve(&event.issuer_cert_id).await? else {
            return self.quarantine(event, &event_hash, vec![format!("cert:{}", event.issuer_cert_id)]).await;
        };

        if cert.holder_pubkey() != event.issuer_pubkey {
            return Ok(IngestResult::invalid("Event issuer_pubkey does not match the cert holder_pubkey."));
        }
        if !ChainVerifier::verify_issuer_event_signature(event, &event.issuer_pubkey) {
            return Ok(IngestResult::invalid("Invalid IssuerEvent signature."));
        }
        if self.certs.is_revoked(&event.issuer_cert_id).await? {
            return Ok(IngestResult::invalid(format!(
                "Cert {} is revoked and cannot issue new events.",
                event.issuer_cert_id
            )));
        }
        let authorized = match &cert {
            StoredCert::Operational(c) => ChainVerifier::verify_operational_authorized_for_action(c, &event.action, event.issued_at, true),
            StoredCert::Reseller(c) => ChainVerifier::verify_reseller_authorized_for_action(c, &event.action, event.issued_at, true),
            StoredCert::ReleaseSigner(_) => false,
        };
        if !authorized {
            return Ok(IngestResult::invalid("Cert is not authorized for this action/time (capability/validity window)."));
        }

        let mut prev_event = None;
        if event.sequence > 1 {
            let row = sqlx::query(
                "SELECT * FROM license_issuer_events WHERE issuer_pubkey = ? AND sequence = ? AND status = ? LIMIT 1",
            )
            .bind(&event.issuer_pubkey)
            .bind(event.sequence - 1)
            .bind(STATUS_VALID)
            .fetch_optional(&self.pool)
            .await?;
            let Some(row) = row else {
                let missing = vec![format!("parent:{}:{}", event.issuer_pubkey, event.sequence - 1)];
                return self.quarantine(event, &event_hash, missing).await;
            };
            prev_event = Some(issuer_event_from_row(&row)?);
        }

        if !ChainVerifier::verify_issuer_chain_continuity(event, prev_event.as_ref()) {
            return Ok(IngestResult::invalid("Invalid issuer chain continuity (sequence/prev_hash/issue_counter)."));
        }

        if event.action == ACTION_ISSUE
            && let StoredCert::Reseller(reseller) = &cert
        {
            let mut topups = Vec::new();
            for reference in &event.authorization_refs {
                let payload: Option<String> = sqlx::query_scalar(
                    "SELECT payload FROM license_authority_events WHERE event_hash = ? AND action = ? AND status = ?",
                )
                .bind(reference)
                .bind(ACTION_QUOTA_TOPUP)
                .bind(STATUS_VALID)
                .fetch_optional(&self.pool)
                .await?;
                let Some(topup) = payload.and_then(|raw| serde_json::from_str::<QuotaTopup>(&raw).ok()) else {
                    return self.quarantine(event, &event_hash, vec![format!("authorization_ref:{reference}")]).await;
                };
                topups.push(topup);
            }
            let previous_counter = prev_event.as_ref().map_or(0, |prev| prev.issue_counter);
            let quota = QuotaVerifier::effective_quota(reseller, &topups);
            if !QuotaVerifier::is_issue_counter_transition_valid(previous_counter, event, quota) {
                return Ok(IngestResult::invalid("issue_counter exceeds the effective quota or the transition is invalid."));
            }
        }

        save(&self.pool, event, &event_hash, STATUS_VALID, None).await?;
        Ok(IngestResult::valid(event_hash))
    }

    async fn quarantine(
        &self,
        event: &IssuerEvent,
        event_hash: &str,
        missing_refs: Vec<String>,
    ) -> Result<IngestResult, LicenseStoreError> {
        let reason = missing_refs.join(",");
        save(&self.pool, event, event_hash, STATUS_QUARANTINED, Some(&missing_refs)).await?;
        Ok(IngestResult::quarantined(event_hash, reason))
    }
}

/// `LicenseStore::reprocessQuarantine()`: re-ingests quarantined issuer and authority events until no progress.
pub async fn reprocess_quarantine(
    pool: &SqlitePool,
    authority: &crate::store::authority_ingest::AuthorityIngestPipeline,
) -> Result<Vec<IngestResult>, LicenseStoreError> {
    let issuer = LicenseIngestPipeline::new(pool.clone());
    let mut all = Vec::new();
    loop {
        let mut progressed = false;

        let rows = sqlx::query("SELECT * FROM license_issuer_events WHERE status = ?")
            .bind(STATUS_QUARANTINED)
            .fetch_all(pool)
            .await?;
        for row in rows {
            let event = issuer_event_from_row(&row)?;
            let hash: String = sqlx::Row::try_get(&row, "event_hash")?;
            sqlx::query("DELETE FROM license_issuer_events WHERE event_hash = ?").bind(&hash).execute(pool).await?;
            let result = issuer.ingest(&event).await?;
            progressed |= result.outcome == crate::store::ingest_result::IngestOutcome::Valid;
            all.push(result);
        }

        let rows = sqlx::query("SELECT * FROM license_authority_events WHERE status = ?")
            .bind(STATUS_QUARANTINED)
            .fetch_all(pool)
            .await?;
        for row in rows {
            let event = crate::store::license_store::authority_event_from_row(&row)?;
            let hash: String = sqlx::Row::try_get(&row, "event_hash")?;
            sqlx::query("DELETE FROM license_authority_events WHERE event_hash = ?").bind(&hash).execute(pool).await?;
            let result = authority.ingest(&event).await?;
            progressed |= result.outcome == crate::store::ingest_result::IngestOutcome::Valid;
            all.push(result);
        }

        if !progressed {
            return Ok(all);
        }
    }
}

/// `StoredIssuerEvent::fromIssuerEvent(...)->save()`.
async fn save(
    pool: &SqlitePool,
    event: &IssuerEvent,
    event_hash: &str,
    status: &str,
    missing_refs: Option<&[String]>,
) -> Result<(), LicenseStoreError> {
    let now = eloquent_now();
    let refs = serde_json::to_string(&event.authorization_refs).unwrap_or_else(|_| "[]".into());
    let missing = missing_refs.map(|refs| serde_json::to_string(refs).unwrap_or_else(|_| "[]".into()));
    sqlx::query(
        "INSERT INTO license_issuer_events \
         (event_hash, schema_version, network_id, event_id, issuer_pubkey, issuer_cert_id, sequence, prev_event_hash, \
          issue_counter, action, license_commitment, replaces_commitment, issued_at, authorization_refs, signature, \
          status, missing_refs, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(event_hash)
    .bind(event.schema_version)
    .bind(&event.network_id)
    .bind(&event.event_id)
    .bind(&event.issuer_pubkey)
    .bind(&event.issuer_cert_id)
    .bind(event.sequence)
    .bind(&event.prev_event_hash)
    .bind(event.issue_counter)
    .bind(&event.action)
    .bind(&event.license_commitment)
    .bind(&event.replaces_commitment)
    .bind(event.issued_at)
    .bind(refs)
    .bind(event.signature.clone().unwrap_or_default())
    .bind(status)
    .bind(missing)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}
