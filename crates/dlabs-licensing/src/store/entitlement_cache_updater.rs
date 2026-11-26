use std::collections::{HashMap, HashSet};

use sqlx::SqlitePool;

use crate::license::{ChainEntry, LicenseFold, LicensePayload};
use crate::store::license_store::{
    EntitlementCacheRecord, LicenseStore, LicenseStoreError, STATUS_VALID, eloquent_now, issuer_event_from_row,
};

/// Outcome of one recompute; `changed` mirrors when upstream dispatches `EntitlementChanged`.
#[derive(Debug, Clone)]
pub struct EntitlementRecompute {
    pub record: EntitlementCacheRecord,
    pub changed: bool,
}

/// Materializes `LicenseFold::fold()` matching `App\Licensing\Store\EntitlementCacheUpdater`; payloads are private so the caller supplies them.
#[derive(Debug, Clone)]
pub struct EntitlementCacheUpdater {
    pool: SqlitePool,
}

impl EntitlementCacheUpdater {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// `payloads_by_commitment` is keyed by `LicensePayload::commitment()`.
    pub async fn recompute(
        &self,
        license_id: &str,
        payloads_by_commitment: &HashMap<String, LicensePayload>,
        now: i64,
    ) -> Result<EntitlementRecompute, LicenseStoreError> {
        let rows = sqlx::query("SELECT * FROM license_issuer_events WHERE status = ?")
            .bind(STATUS_VALID)
            .fetch_all(&self.pool)
            .await?;
        let events = rows.iter().map(issuer_event_from_row).collect::<Result<Vec<_>, _>>()?;

        let links: Vec<(String, Option<String>)> =
            events.iter().map(|e| (e.license_commitment.clone(), e.replaces_commitment.clone())).collect();
        let reachable = chain_closure(&links, payloads_by_commitment.keys().cloned().collect());

        let chain: Vec<ChainEntry> = events
            .into_iter()
            .filter(|event| reachable.contains(event.license_commitment.as_str()))
            .map(|event| {
                let payload = payloads_by_commitment.get(&event.license_commitment).cloned();
                ChainEntry { event, payload }
            })
            .collect();

        let entitlement = LicenseFold::fold(&chain, now, &[]);
        let store = LicenseStore::new(self.pool.clone());
        let previous = store.entitlement_by_license(license_id).await?;

        let stamp = eloquent_now();
        sqlx::query(
            "INSERT INTO license_entitlement_cache \
             (license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(license_id) DO UPDATE SET product_id = excluded.product_id, node_pubkey = excluded.node_pubkey, \
             kind = excluded.kind, state = excluded.state, effective_expiry = excluded.effective_expiry, \
             reason_code = excluded.reason_code, updated_at = excluded.updated_at",
        )
        .bind(license_id)
        .bind(entitlement.product_id.clone().unwrap_or_default())
        .bind(&entitlement.node_pubkey)
        .bind(&entitlement.kind)
        .bind(entitlement.state.as_str())
        .bind(entitlement.effective_expiry)
        .bind(&entitlement.reason_code)
        .bind(&stamp)
        .bind(&stamp)
        .execute(&self.pool)
        .await?;

        let record = store
            .entitlement_by_license(license_id)
            .await?
            .ok_or_else(|| LicenseStoreError::Corrupt(format!("entitlement {license_id} vanished after upsert")))?;

        // Recompute runs per event; only report a change when the state actually moved.
        let changed = previous.as_ref().is_none_or(|prev| {
            prev.state != record.state || prev.effective_expiry != record.effective_expiry || prev.reason_code != record.reason_code
        });
        Ok(EntitlementRecompute { record, changed })
    }
}

/// Commitments connected to this license through the public chain, starting from the held payload commitments.
fn chain_closure(links: &[(String, Option<String>)], mut reachable: HashSet<String>) -> HashSet<String> {
    loop {
        let mut grew = false;
        for (commitment, replaces) in links {
            let Some(replaces) = replaces else { continue };
            if reachable.contains(commitment) {
                continue;
            }
            if reachable.contains(replaces) {
                reachable.insert(commitment.clone());
                grew = true;
            }
        }
        if !grew {
            return reachable;
        }
    }
}
