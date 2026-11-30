//! One-shot replication of Root-authored authority events between nodes: export what this store accepted, import it elsewhere through the same pipeline.

use sqlx::{Row, SqlitePool};

use crate::governance::AuthorityEvent;
use crate::store::authority_ingest::AuthorityIngestPipeline;
use crate::store::ingest_result::IngestOutcome;
use crate::store::root_policy_store::RootPolicyStore;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub valid: usize,
    pub duplicate: usize,
    /// `(event_id, reason)` for events the local policy refused.
    pub invalid: Vec<(String, String)>,
}

/// Every valid event this store holds, oldest first.
pub async fn export_events(pool: &SqlitePool) -> Result<Vec<AuthorityEvent>, String> {
    let rows = sqlx::query(
        "SELECT * FROM license_authority_events WHERE status = 'valid' ORDER BY authority_sequence, event_hash",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;

    rows.into_iter()
        .map(|row| {
            let column = |name: &str| row.try_get::<String, _>(name).map_err(|error| format!("{name}: {error}"));
            let optional = |name: &str| row.try_get::<Option<String>, _>(name).map_err(|error| format!("{name}: {error}"));
            let number = |name: &str| row.try_get::<i64, _>(name).map_err(|error| format!("{name}: {error}"));
            let payload = column("payload")?;
            Ok(AuthorityEvent {
                network_id: column("network_id")?,
                event_id: column("event_id")?,
                action: column("action")?,
                authority_id: column("authority_id")?,
                authority_pubkey: optional("authority_pubkey")?,
                authority_sequence: number("authority_sequence")?.max(0) as u64,
                prev_authority_hash: optional("prev_authority_hash")?,
                payload: serde_json::from_str(&payload).map_err(|error| format!("payload: {error}"))?,
                root_epoch: number("root_epoch")?.max(0) as u32,
                signature: optional("signature")?,
                root_signatures: optional("root_signatures")?
                    .and_then(|raw| serde_json::from_str(&raw).ok()),
                schema_version: number("schema_version")?.max(0) as u32,
            })
        })
        .collect()
}

/// Feeds every event through `AuthorityIngestPipeline`; chain continuity and Root signatures decide.
pub async fn import_events(
    pool: &SqlitePool,
    roots: RootPolicyStore,
    events: &[AuthorityEvent],
) -> Result<ImportReport, String> {
    let pipeline = AuthorityIngestPipeline::new(pool.clone(), roots);
    let mut report = ImportReport::default();
    for event in events {
        match pipeline.ingest(event).await.map_err(|error| error.to_string())? {
            result if result.outcome == IngestOutcome::Valid => report.valid += 1,
            result if result.outcome == IngestOutcome::Duplicate => report.duplicate += 1,
            result => report.invalid.push((
                event.event_id.clone(),
                result.reason.unwrap_or_else(|| format!("{:?}", result.outcome)),
            )),
        }
    }
    Ok(report)
}
