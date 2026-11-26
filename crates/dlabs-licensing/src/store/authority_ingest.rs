use serde_json::Value;
use sqlx::SqlitePool;

use crate::capability::Capability;
use crate::domain_separation::{NETWORK_ID, SCHEMA_VERSION};
use crate::governance::{
    ACTION_CASCADE_REVOKE, ACTION_CERT_ISSUE, ACTION_CERT_REVOKE, ACTION_QUOTA_ADJUSTMENT, ACTION_QUOTA_TOPUP,
    ACTION_ROOT_ROTATE, AuthorityEvent,
};
use crate::store::cert_store::CertStore;
use crate::store::ingest_result::IngestResult;
use crate::store::license_store::{
    LicenseStoreError, STATUS_QUARANTINED, STATUS_VALID, authority_event_from_row, eloquent_now,
};
use crate::store::root_policy_store::RootPolicyStore;
use crate::store::stored_cert::StoredCert;
use crate::verifier::ChainVerifier;

/// Ingests the governance forest matching `App\Licensing\Store\AuthorityIngestPipeline`.
#[derive(Debug, Clone)]
pub struct AuthorityIngestPipeline {
    pool: SqlitePool,
    root_policies: RootPolicyStore,
    certs: CertStore,
}

impl AuthorityIngestPipeline {
    pub fn new(pool: SqlitePool, root_policies: RootPolicyStore) -> Self {
        Self { certs: CertStore::new(pool.clone()), pool, root_policies }
    }

    pub async fn ingest(&self, event: &AuthorityEvent) -> Result<IngestResult, LicenseStoreError> {
        if event.network_id != NETWORK_ID {
            return Ok(IngestResult::invalid("Unknown network_id"));
        }
        if event.schema_version != SCHEMA_VERSION {
            return Ok(IngestResult::invalid("Unknown schema_version"));
        }

        let event_hash = event.event_hash().map_err(|e| LicenseStoreError::Corrupt(e.to_string()))?;
        if exists(&self.pool, &event_hash).await? {
            return Ok(IngestResult::duplicate(event_hash));
        }

        let check = if event.is_root_authored() {
            self.verify_root_authored(event).await?
        } else {
            self.verify_signer_authored(event, &event_hash).await?
        };
        if let Some(result) = check {
            return Ok(result);
        }

        if event.is_genesis() {
            let epoch = root_epoch_of(&event.authority_id);
            // A genesis at root:epoch{N>1} requires a valid root-rotate that opened that epoch.
            if event.is_root_authored() && epoch > 1 && !self.epoch_opened(epoch).await? {
                return Ok(IngestResult::invalid(format!(
                    "root:epoch{epoch} has not been opened by a root-rotate; two active epochs without a link are rejected."
                )));
            }
        } else {
            let prev = sqlx::query(
                "SELECT * FROM license_authority_events WHERE authority_id = ? AND authority_sequence = ? AND status = ? LIMIT 1",
            )
            .bind(&event.authority_id)
            .bind(i64::try_from(event.authority_sequence.saturating_sub(1)).unwrap_or(i64::MAX))
            .bind(STATUS_VALID)
            .fetch_optional(&self.pool)
            .await?;

            let Some(prev) = prev else {
                let missing = vec![format!("parent:{}:{}", event.authority_id, event.authority_sequence.saturating_sub(1))];
                return self.quarantine(event, &event_hash, missing).await;
            };
            let prev = authority_event_from_row(&prev)?;
            if !ChainVerifier::verify_authority_chain_continuity(event, Some(&prev)) {
                return Ok(IngestResult::invalid("Invalid authority chain continuity (sequence/prev_hash/hash mismatch)."));
            }
        }

        save(&self.pool, event, &event_hash, STATUS_VALID, None).await?;
        Ok(IngestResult::valid(event_hash))
    }

    async fn verify_root_authored(&self, event: &AuthorityEvent) -> Result<Option<IngestResult>, LicenseStoreError> {
        let Some(policy) = self.root_policies.for_epoch(event.root_epoch).await? else {
            return Ok(Some(IngestResult::invalid(format!("Unknown RootPolicy epoch {}.", event.root_epoch))));
        };
        if !ChainVerifier::verify_authority_event_signature(event, Some(&policy), None) {
            return Ok(Some(IngestResult::invalid("Invalid root threshold signature for this AuthorityEvent.")));
        }
        Ok(None)
    }

    async fn verify_signer_authored(
        &self,
        event: &AuthorityEvent,
        event_hash: &str,
    ) -> Result<Option<IngestResult>, LicenseStoreError> {
        let Some(cert) = self.certs.resolve(&event.authority_id).await? else {
            let missing = vec![format!("cert:{}", event.authority_id)];
            return self.quarantine(event, event_hash, missing).await.map(Some);
        };
        let StoredCert::Operational(cert) = cert else {
            return Ok(Some(IngestResult::invalid(
                "A signer-authored governance event is only valid from an OperationalSignerCert.",
            )));
        };
        if !ChainVerifier::verify_authority_event_signature(event, None, Some(&cert.holder_pubkey)) {
            return Ok(Some(IngestResult::invalid("Invalid signer signature for this AuthorityEvent.")));
        }
        if let Some(required) = capability_for(&event.action)
            && !cert.has_capability(required)
        {
            return Ok(Some(IngestResult::invalid(format!(
                "Cert {} lacks capability {}.",
                event.authority_id,
                required.as_str()
            ))));
        }
        Ok(None)
    }

    async fn epoch_opened(&self, epoch: u32) -> Result<bool, LicenseStoreError> {
        let payloads: Vec<String> = sqlx::query_scalar("SELECT payload FROM license_authority_events WHERE action = ? AND status = ?")
            .bind(ACTION_ROOT_ROTATE)
            .bind(STATUS_VALID)
            .fetch_all(&self.pool)
            .await?;
        Ok(payloads.iter().filter_map(|raw| serde_json::from_str::<Value>(raw).ok()).any(|payload| {
            payload.pointer("/new_policy/epoch").and_then(Value::as_u64) == Some(u64::from(epoch))
        }))
    }

    async fn quarantine(
        &self,
        event: &AuthorityEvent,
        event_hash: &str,
        missing_refs: Vec<String>,
    ) -> Result<IngestResult, LicenseStoreError> {
        let reason = missing_refs.join(",");
        save(&self.pool, event, event_hash, STATUS_QUARANTINED, Some(&missing_refs)).await?;
        Ok(IngestResult::quarantined(event_hash, reason))
    }
}

fn capability_for(action: &str) -> Option<Capability> {
    match action {
        ACTION_CERT_ISSUE => Some(Capability::ResellerIssue),
        ACTION_CERT_REVOKE => Some(Capability::ResellerRevoke),
        ACTION_QUOTA_TOPUP | ACTION_QUOTA_ADJUSTMENT => Some(Capability::ResellerTopup),
        ACTION_CASCADE_REVOKE => Some(Capability::ResellerRevokeCascade),
        _ => None,
    }
}

fn root_epoch_of(authority_id: &str) -> u32 {
    authority_id.trim_start_matches("root:epoch").parse().unwrap_or(0)
}

async fn exists(pool: &SqlitePool, event_hash: &str) -> Result<bool, LicenseStoreError> {
    Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM license_authority_events WHERE event_hash = ?")
        .bind(event_hash)
        .fetch_one(pool)
        .await?
        > 0)
}

/// `StoredAuthorityEvent::fromAuthorityEvent(...)->save()`.
async fn save(
    pool: &SqlitePool,
    event: &AuthorityEvent,
    event_hash: &str,
    status: &str,
    missing_refs: Option<&[String]>,
) -> Result<(), LicenseStoreError> {
    let now = eloquent_now();
    let root_signatures = event
        .root_signatures
        .as_ref()
        .map(|sigs| serde_json::to_string(sigs).unwrap_or_else(|_| "[]".into()));
    let missing = missing_refs.map(|refs| serde_json::to_string(refs).unwrap_or_else(|_| "[]".into()));
    sqlx::query(
        "INSERT INTO license_authority_events \
         (event_hash, schema_version, network_id, event_id, action, authority_id, authority_pubkey, authority_sequence, \
          prev_authority_hash, payload, root_epoch, signature, root_signatures, status, missing_refs, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(event_hash)
    .bind(i64::from(event.schema_version))
    .bind(&event.network_id)
    .bind(&event.event_id)
    .bind(&event.action)
    .bind(&event.authority_id)
    .bind(&event.authority_pubkey)
    .bind(i64::try_from(event.authority_sequence).unwrap_or(i64::MAX))
    .bind(&event.prev_authority_hash)
    .bind(event.payload.to_string())
    .bind(i64::from(event.root_epoch))
    .bind(&event.signature)
    .bind(root_signatures)
    .bind(status)
    .bind(missing)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}
