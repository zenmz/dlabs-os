use serde::Serialize;
use serde_json::{Map, Value, json};
use sqlx::{Row, SqlitePool};

use crate::cert::SignatureEntry;
use crate::governance::AuthorityEvent;
use crate::license::{Entitlement, EntitlementState, IssuerEvent, IssuerEventFields};
use crate::runtime::{LicenseFreshness, TrialRecord};
use crate::verifier::ForkDetector;

pub const STATUS_VALID: &str = "valid";
pub const STATUS_QUARANTINED: &str = "quarantined";

#[derive(Debug, thiserror::Error)]
pub enum LicenseStoreError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error("{0}")]
    Corrupt(String),
}

/// `license_entitlement_cache` row (`EntitlementCacheRecord`): materialized fold, not a source of truth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntitlementCacheRecord {
    pub license_id: String,
    pub product_id: String,
    pub node_pubkey: Option<String>,
    pub kind: Option<String>,
    pub state: String,
    pub effective_expiry: Option<i64>,
    pub reason_code: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl EntitlementCacheRecord {
    pub fn to_entitlement(&self) -> Result<Entitlement, LicenseStoreError> {
        let state = EntitlementState::parse(&self.state)
            .ok_or_else(|| LicenseStoreError::Corrupt(format!("Unknown entitlement state: {}", self.state)))?;
        Ok(Entitlement {
            state,
            license_id: Some(self.license_id.clone()),
            product_id: Some(self.product_id.clone()),
            kind: self.kind.clone(),
            node_pubkey: self.node_pubkey.clone(),
            effective_expiry: self.effective_expiry,
            reason_code: self.reason_code.clone(),
        })
    }

    fn summary_value(&self) -> Value {
        json!({
            "license_id": self.license_id,
            "product_id": self.product_id,
            "node_pubkey": self.node_pubkey,
            "kind": self.kind,
            "state": self.state,
            "effective_expiry": self.effective_expiry,
            "reason_code": self.reason_code,
        })
    }
}

/// Query facade over the license tables matching `App\Licensing\Store\LicenseStore`.
#[derive(Debug, Clone)]
pub struct LicenseStore {
    pool: SqlitePool,
}

impl LicenseStore {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    /// Materialized entitlement for one product_id, if any.
    pub async fn entitlement_for(&self, product_id: &str) -> Result<Option<EntitlementCacheRecord>, LicenseStoreError> {
        let row = sqlx::query(
            "SELECT license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at \
             FROM license_entitlement_cache WHERE product_id = ? LIMIT 1",
        )
        .bind(product_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| entitlement_from_row(&row)).transpose()
    }

    /// Materialized entitlement row by its primary key.
    pub async fn entitlement_by_license(&self, license_id: &str) -> Result<Option<EntitlementCacheRecord>, LicenseStoreError> {
        let row = sqlx::query(
            "SELECT license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at \
             FROM license_entitlement_cache WHERE license_id = ?",
        )
        .bind(license_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| entitlement_from_row(&row)).transpose()
    }

    /// Every materialized entitlement (all states), ordered by product_id.
    pub async fn entitlements(&self) -> Result<Vec<EntitlementCacheRecord>, LicenseStoreError> {
        sqlx::query(
            "SELECT license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at \
             FROM license_entitlement_cache ORDER BY product_id",
        )
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(entitlement_from_row)
        .collect()
    }

    /// Every stored trial row, ordered by product_id.
    pub async fn trials(&self) -> Result<Vec<TrialRecord>, LicenseStoreError> {
        sqlx::query(
            "SELECT product_id, node_pubkey, started_at, expires_at, last_seen_wall_clock, mac \
             FROM license_trials ORDER BY product_id",
        )
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(trial_from_row)
        .collect()
    }

    pub async fn trial_for(&self, product_id: &str) -> Result<Option<TrialRecord>, LicenseStoreError> {
        let row = sqlx::query(
            "SELECT product_id, node_pubkey, started_at, expires_at, last_seen_wall_clock, mac \
             FROM license_trials WHERE product_id = ?",
        )
        .bind(product_id)
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| trial_from_row(&row)).transpose()
    }

    /// Inserts a new trial; `false` when a row for the product already exists.
    pub async fn insert_trial(&self, record: &TrialRecord) -> Result<bool, LicenseStoreError> {
        let now = eloquent_now();
        let result = sqlx::query(
            "INSERT INTO license_trials (product_id, node_pubkey, started_at, expires_at, last_seen_wall_clock, mac, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(product_id) DO NOTHING",
        )
        .bind(&record.product_id)
        .bind(&record.node_pubkey)
        .bind(record.started_at)
        .bind(record.expires_at)
        .bind(record.last_seen_wall_clock)
        .bind(&record.mac)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() == 1)
    }

    pub async fn update_trial(&self, record: &TrialRecord) -> Result<(), LicenseStoreError> {
        sqlx::query(
            "UPDATE license_trials SET node_pubkey = ?, started_at = ?, expires_at = ?, last_seen_wall_clock = ?, mac = ?, updated_at = ? \
             WHERE product_id = ?",
        )
        .bind(&record.node_pubkey)
        .bind(record.started_at)
        .bind(record.expires_at)
        .bind(record.last_seen_wall_clock)
        .bind(&record.mac)
        .bind(eloquent_now())
        .bind(&record.product_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Issuer events of one issuer for `GET /api/licenses/events`, in sequence order.
    pub async fn issuer_events(&self, issuer_pubkey: &str) -> Result<Vec<Value>, LicenseStoreError> {
        let rows = sqlx::query(
            "SELECT event_hash, sequence, action, status, license_commitment, issued_at \
             FROM license_issuer_events WHERE issuer_pubkey = ? ORDER BY sequence",
        )
        .bind(issuer_pubkey)
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|row| {
                Ok(json!({
                    "event_hash": row.try_get::<String, _>("event_hash")?,
                    "sequence": row.try_get::<i64, _>("sequence")?,
                    "action": row.try_get::<String, _>("action")?,
                    "status": row.try_get::<String, _>("status")?,
                    "license_commitment": row.try_get::<String, _>("license_commitment")?,
                    "issued_at": row.try_get::<i64, _>("issued_at")?,
                }))
            })
            .collect()
    }

    /// issuer_pubkey values with fork evidence among valid events.
    pub async fn forked_issuers(&self) -> Result<Vec<String>, LicenseStoreError> {
        let mut forked = Vec::new();
        for pubkey in self.distinct_valid("license_issuer_events", "issuer_pubkey").await? {
            let rows = sqlx::query("SELECT * FROM license_issuer_events WHERE issuer_pubkey = ? AND status = ?")
                .bind(&pubkey)
                .bind(STATUS_VALID)
                .fetch_all(&self.pool)
                .await?;
            let events = rows.iter().map(issuer_event_from_row).collect::<Result<Vec<_>, _>>()?;
            if ForkDetector::has_fork(&ForkDetector::detect_issuer_forks(&events)) {
                forked.push(pubkey);
            }
        }
        Ok(forked)
    }

    /// authority_id values with governance fork evidence among valid events.
    pub async fn forked_authorities(&self) -> Result<Vec<String>, LicenseStoreError> {
        let mut forked = Vec::new();
        for authority_id in self.distinct_valid("license_authority_events", "authority_id").await? {
            let rows = sqlx::query("SELECT * FROM license_authority_events WHERE authority_id = ? AND status = ?")
                .bind(&authority_id)
                .bind(STATUS_VALID)
                .fetch_all(&self.pool)
                .await?;
            let events = rows.iter().map(authority_event_from_row).collect::<Result<Vec<_>, _>>()?;
            if ForkDetector::has_fork(&ForkDetector::detect_authority_forks(&events)) {
                forked.push(authority_id);
            }
        }
        Ok(forked)
    }

    /// `statusSummary()`: event counts, held entitlements, forks and the latest checkpoint.
    pub async fn status_summary(&self) -> Result<Map<String, Value>, LicenseStoreError> {
        let entitlements = sqlx::query(
            "SELECT license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code, created_at, updated_at \
             FROM license_entitlement_cache ORDER BY product_id",
        )
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(|row| entitlement_from_row(row).map(|record| record.summary_value()))
        .collect::<Result<Vec<_>, _>>()?;

        let mut summary = Map::new();
        summary.insert("issuer_events_valid".into(), self.count_status("license_issuer_events", STATUS_VALID).await?.into());
        summary.insert("issuer_events_quarantined".into(), self.count_status("license_issuer_events", STATUS_QUARANTINED).await?.into());
        summary.insert("authority_events_valid".into(), self.count_status("license_authority_events", STATUS_VALID).await?.into());
        summary.insert("authority_events_quarantined".into(), self.count_status("license_authority_events", STATUS_QUARANTINED).await?.into());
        summary.insert("entitlements".into(), Value::Array(entitlements));
        summary.insert("forked_issuers".into(), json!(self.forked_issuers().await?));
        summary.insert("forked_authorities".into(), json!(self.forked_authorities().await?));
        summary.insert("latest_checkpoint".into(), self.latest_checkpoint().await?);
        Ok(summary)
    }

    /// `LicenseFreshness::summary()` at `now`.
    pub async fn freshness(&self, now: i64) -> Result<LicenseFreshness, LicenseStoreError> {
        Ok(LicenseFreshness::new(
            self.last_mesh_sync_at().await?,
            now,
            self.forked_issuers().await?,
            self.forked_authorities().await?,
        ))
    }

    /// Latest checkpoint, else the latest ingested event.
    pub async fn last_mesh_sync_at(&self) -> Result<Option<i64>, LicenseStoreError> {
        let checkpoint: Option<i64> = sqlx::query_scalar("SELECT MAX(generated_at) FROM license_checkpoints")
            .fetch_one(&self.pool)
            .await?;
        if checkpoint.is_some() {
            return Ok(checkpoint);
        }

        let issuer: Option<String> = sqlx::query_scalar("SELECT CAST(MAX(updated_at) AS TEXT) FROM license_issuer_events")
            .fetch_one(&self.pool)
            .await?;
        let authority: Option<String> = sqlx::query_scalar("SELECT CAST(MAX(updated_at) AS TEXT) FROM license_authority_events")
            .fetch_one(&self.pool)
            .await?;
        let latest = to_timestamp(issuer.as_deref()).max(to_timestamp(authority.as_deref()));
        Ok((latest > 0).then_some(latest))
    }

    async fn latest_checkpoint(&self) -> Result<Value, LicenseStoreError> {
        let Some(row) = sqlx::query(
            "SELECT id, generated_at, authority_heads, issuer_heads, merkle_root_of_events, signer_cert_id, signature, created_at, updated_at \
             FROM license_checkpoints ORDER BY generated_at DESC LIMIT 1",
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(Value::Null);
        };
        Ok(json!({
            "id": row.try_get::<i64, _>("id")?,
            "generated_at": row.try_get::<i64, _>("generated_at")?,
            "authority_heads": json_column(&row, "authority_heads")?,
            "issuer_heads": json_column(&row, "issuer_heads")?,
            "merkle_root_of_events": row.try_get::<String, _>("merkle_root_of_events")?,
            "signer_cert_id": row.try_get::<String, _>("signer_cert_id")?,
            "signature": row.try_get::<String, _>("signature")?,
            "created_at": eloquent_timestamp(row.try_get("created_at")?),
            "updated_at": eloquent_timestamp(row.try_get("updated_at")?),
        }))
    }

    async fn count_status(&self, table: &str, status: &str) -> Result<i64, LicenseStoreError> {
        Ok(sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table} WHERE status = ?"))
            .bind(status)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn distinct_valid(&self, table: &str, column: &str) -> Result<Vec<String>, LicenseStoreError> {
        Ok(sqlx::query_scalar(&format!("SELECT DISTINCT {column} FROM {table} WHERE status = ?"))
            .bind(STATUS_VALID)
            .fetch_all(&self.pool)
            .await?)
    }
}

impl EntitlementCacheRecord {
    /// Full row as Eloquent serializes it (`GET /api/licenses/entitlements/{product_id}`).
    pub fn to_value(&self) -> Value {
        let mut value = self.summary_value();
        if let Value::Object(map) = &mut value {
            map.insert("created_at".into(), json!(eloquent_timestamp(self.created_at.clone())));
            map.insert("updated_at".into(), json!(eloquent_timestamp(self.updated_at.clone())));
        }
        value
    }
}

fn trial_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<TrialRecord, LicenseStoreError> {
    Ok(TrialRecord {
        product_id: row.try_get("product_id")?,
        node_pubkey: row.try_get("node_pubkey")?,
        started_at: row.try_get("started_at")?,
        expires_at: row.try_get("expires_at")?,
        last_seen_wall_clock: row.try_get("last_seen_wall_clock")?,
        mac: row.try_get("mac")?,
    })
}

fn entitlement_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<EntitlementCacheRecord, LicenseStoreError> {
    Ok(EntitlementCacheRecord {
        license_id: row.try_get("license_id")?,
        product_id: row.try_get("product_id")?,
        node_pubkey: row.try_get("node_pubkey")?,
        kind: row.try_get("kind")?,
        state: row.try_get("state")?,
        effective_expiry: row.try_get("effective_expiry")?,
        reason_code: row.try_get("reason_code")?,
        created_at: text_column(row, "created_at")?,
        updated_at: text_column(row, "updated_at")?,
    })
}

pub(crate) fn issuer_event_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<IssuerEvent, LicenseStoreError> {
    let authorization_refs = match json_column(row, "authorization_refs")? {
        Value::Null => Vec::new(),
        refs => serde_json::from_value(refs).map_err(|e| LicenseStoreError::Corrupt(format!("authorization_refs: {e}")))?,
    };
    IssuerEvent::new(IssuerEventFields {
        network_id: row.try_get("network_id")?,
        event_id: row.try_get("event_id")?,
        issuer_pubkey: row.try_get("issuer_pubkey")?,
        issuer_cert_id: row.try_get("issuer_cert_id")?,
        sequence: row.try_get("sequence")?,
        prev_event_hash: row.try_get("prev_event_hash")?,
        issue_counter: row.try_get("issue_counter")?,
        action: row.try_get("action")?,
        license_commitment: row.try_get("license_commitment")?,
        replaces_commitment: row.try_get("replaces_commitment")?,
        issued_at: row.try_get("issued_at")?,
        authorization_refs,
        signature: row.try_get("signature")?,
        schema_version: row.try_get("schema_version")?,
    })
    .map_err(|e| LicenseStoreError::Corrupt(e.to_string()))
}

pub(crate) fn authority_event_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<AuthorityEvent, LicenseStoreError> {
    let root_signatures: Option<Vec<SignatureEntry>> = match json_column(row, "root_signatures")? {
        Value::Null => None,
        sigs => Some(serde_json::from_value(sigs).map_err(|e| LicenseStoreError::Corrupt(format!("root_signatures: {e}")))?),
    };
    let payload = match json_column(row, "payload")? {
        Value::Null => Value::Array(Vec::new()),
        payload => payload,
    };
    let int = |name: &str| -> Result<i64, LicenseStoreError> { Ok(row.try_get::<i64, _>(name)?) };
    let narrow = |name: &str, value: i64| LicenseStoreError::Corrupt(format!("{name} out of range: {value}"));
    let (sequence, epoch, schema) = (int("authority_sequence")?, int("root_epoch")?, int("schema_version")?);
    Ok(AuthorityEvent {
        network_id: row.try_get("network_id")?,
        event_id: row.try_get("event_id")?,
        action: row.try_get("action")?,
        authority_id: row.try_get("authority_id")?,
        authority_pubkey: row.try_get("authority_pubkey")?,
        authority_sequence: u64::try_from(sequence).map_err(|_| narrow("authority_sequence", sequence))?,
        prev_authority_hash: row.try_get("prev_authority_hash")?,
        payload,
        root_epoch: u32::try_from(epoch).map_err(|_| narrow("root_epoch", epoch))?,
        signature: row.try_get("signature")?,
        root_signatures,
        schema_version: u32::try_from(schema).map_err(|_| narrow("schema_version", schema))?,
    })
}

/// A JSON-cast column (`'array'` cast); NULL stays null.
pub(crate) fn json_column(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<Value, LicenseStoreError> {
    match row.try_get::<Option<String>, _>(name)? {
        None => Ok(Value::Null),
        Some(raw) => serde_json::from_str(&raw).map_err(|e| LicenseStoreError::Corrupt(format!("{name}: {e}"))),
    }
}

fn text_column(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<Option<String>, LicenseStoreError> {
    Ok(row.try_get::<Option<String>, _>(name)?)
}

/// Laravel's `freshTimestamp()` storage format.
pub(crate) fn eloquent_now() -> String {
    chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn parse_datetime(raw: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .ok()
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f")
                .ok()
                .map(|naive| naive.and_utc())
        })
}

/// Eloquent's JSON date serialization (`2026-01-02T03:04:05.000000Z`).
fn eloquent_timestamp(raw: Option<String>) -> Option<String> {
    raw.map(|raw| match parse_datetime(&raw) {
        Some(dt) => dt.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        None => raw,
    })
}

fn to_timestamp(raw: Option<&str>) -> i64 {
    let Some(raw) = raw else { return 0 };
    if let Ok(n) = raw.trim().parse::<f64>() {
        return n as i64;
    }
    parse_datetime(raw).map_or(0, |dt| dt.timestamp())
}
