use chrono::{NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};

use crate::runtime::LicenseService;
use crate::store::{LicenseStore, LicenseStoreError};

pub const CORE_PRODUCT_ID: &str = "dlabsos-core";

/// Installed package slugs, split because a closed widget weighs differently from a closed plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateSurfaces {
    pub plugins: Vec<String>,
    pub widgets: Vec<String>,
}

/// One day of core-gate readiness observation (`license_gate_snapshots`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GateSnapshot {
    pub id: i64,
    pub observed_on: String,
    pub core_status: String,
    pub core_allowed: bool,
    pub trials: Vec<Value>,
    pub clock_suspicious: bool,
    pub stale: bool,
    pub forked: bool,
    pub would_block_count: i64,
    pub would_block_slugs: Vec<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl GateSnapshot {
    /// Healthy = no clock/stale/fork signal and every running trial alive; `core_allowed` is deliberately not required.
    pub fn is_healthy(&self) -> bool {
        !(self.clock_suspicious || self.stale || self.forked)
            && self.trials.iter().all(|trial| !trial.get("days_left").is_none_or(Value::is_null))
    }
}

/// Observation-only readiness of the core gate (`licensing.core_gate` stays off); never gates anything.
pub struct GateReadiness<'a> {
    pool: SqlitePool,
    store: LicenseStore,
    license: &'a LicenseService,
    surfaces: GateSurfaces,
    recovery: &'a [&'a str],
    armed: bool,
}

impl std::fmt::Debug for GateReadiness<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GateReadiness").field("surfaces", &self.surfaces).field("armed", &self.armed).finish_non_exhaustive()
    }
}

impl<'a> GateReadiness<'a> {
    pub fn new(pool: SqlitePool, license: &'a LicenseService, surfaces: GateSurfaces, recovery: &'a [&'a str], armed: bool) -> Self {
        Self { store: LicenseStore::new(pool.clone()), pool, license, surfaces, recovery, armed }
    }

    /// Surfaces that WOULD close if the gate were armed today: installed plugins and widgets minus the recovery surfaces.
    pub fn simulate(&self) -> Value {
        let open = |slugs: &[String]| -> Vec<String> {
            let mut kept: Vec<String> = slugs.iter().filter(|s| !self.recovery.contains(&s.as_str())).cloned().collect();
            kept.sort();
            kept.dedup();
            kept
        };
        let plugins = open(&self.surfaces.plugins);
        let widgets = open(&self.surfaces.widgets);
        let slugs: Vec<&String> = plugins.iter().chain(&widgets).collect();
        json!({ "plugins": plugins, "widgets": widgets, "slugs": slugs, "count": slugs.len() })
    }

    /// Idempotent per UTC day: records the state as-is via `status()`, which never starts a trial.
    ///
    /// # Errors
    /// Database failures.
    pub async fn snapshot_today(&self) -> Result<GateSnapshot, LicenseStoreError> {
        self.snapshot_on(Utc::now().date_naive()).await
    }

    /// [`Self::snapshot_today`] for an explicit day.
    ///
    /// # Errors
    /// Database failures.
    pub async fn snapshot_on(&self, day: NaiveDate) -> Result<GateSnapshot, LicenseStoreError> {
        let day = day.format("%Y-%m-%d").to_string();
        if let Some(existing) = self.find(&day).await? {
            return Ok(existing);
        }

        let core = self.license.status(&self.store, CORE_PRODUCT_ID).await?;
        let trials = self.running_trials().await?;
        let freshness = self.store.freshness(Utc::now().timestamp()).await?;
        let simulation = self.simulate();
        let clock_suspicious = trials.iter().any(|t| t["clock_suspicious"].as_bool().unwrap_or(false));
        let now = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();

        sqlx::query(
            "INSERT OR IGNORE INTO license_gate_snapshots (observed_on, core_status, core_allowed, trials, clock_suspicious, \
             stale, forked, would_block_count, would_block_slugs, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(format!("{day} 00:00:00"))
        .bind(&core.status)
        .bind(core.allowed)
        .bind(Value::Array(trials).to_string())
        .bind(clock_suspicious)
        .bind(freshness.stale)
        .bind(freshness.forked)
        .bind(simulation["count"].as_i64().unwrap_or(0))
        .bind(simulation["slugs"].to_string())
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;

        self.find(&day)
            .await?
            .ok_or_else(|| LicenseStoreError::Corrupt(format!("Gate snapshot for {day} was not stored")))
    }

    /// Today's state plus the number of consecutive healthy days ending today.
    ///
    /// # Errors
    /// Database failures.
    pub async fn summary(&self) -> Result<Value, LicenseStoreError> {
        let today = self.snapshot_today().await?;
        let all = self.all_newest_first().await?;
        let healthy_streak_days = all.iter().take_while(|s| s.is_healthy()).count();
        Ok(json!({
            "armed": self.armed,
            "core_status": today.core_status,
            "core_allowed": today.core_allowed,
            "trials": today.trials,
            "clock_suspicious": today.clock_suspicious,
            "stale": today.stale,
            "forked": today.forked,
            "healthy_streak_days": healthy_streak_days,
            "observed_days": all.len(),
            "would_block": self.simulate(),
        }))
    }

    /// Trials actually running, for any product (the core trial does not exist while the gate is off).
    async fn running_trials(&self) -> Result<Vec<Value>, LicenseStoreError> {
        let mut trials = Vec::new();
        for record in self.store.trials().await? {
            let evaluation = self.license.trial_service().evaluate(&self.store, &record.product_id).await?;
            let mut trial = json!({ "product_id": record.product_id });
            if let (Some(obj), Value::Object(eval)) = (trial.as_object_mut(), evaluation.to_value()) {
                obj.extend(eval);
            }
            trials.push(trial);
        }
        Ok(trials)
    }

    async fn find(&self, day: &str) -> Result<Option<GateSnapshot>, LicenseStoreError> {
        let row = sqlx::query("SELECT * FROM license_gate_snapshots WHERE date(observed_on) = ? LIMIT 1")
            .bind(day)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.as_ref().map(snapshot_from_row))
    }

    async fn all_newest_first(&self) -> Result<Vec<GateSnapshot>, LicenseStoreError> {
        let rows = sqlx::query("SELECT * FROM license_gate_snapshots ORDER BY observed_on DESC").fetch_all(&self.pool).await?;
        Ok(rows.iter().map(snapshot_from_row).collect())
    }
}

fn snapshot_from_row(row: &sqlx::sqlite::SqliteRow) -> GateSnapshot {
    let json_list = |column: &str| -> Vec<Value> {
        row.try_get::<String, _>(column).ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default()
    };
    let observed: String = row.try_get("observed_on").unwrap_or_default();
    GateSnapshot {
        id: row.try_get("id").unwrap_or(0),
        // Eloquent's `date` cast serializes as midnight UTC in ISO-8601.
        observed_on: format!("{}T00:00:00.000000Z", observed.get(..10).unwrap_or(&observed)),
        core_status: row.try_get("core_status").unwrap_or_default(),
        core_allowed: row.try_get("core_allowed").unwrap_or(false),
        trials: json_list("trials"),
        clock_suspicious: row.try_get("clock_suspicious").unwrap_or(false),
        stale: row.try_get("stale").unwrap_or(false),
        forked: row.try_get("forked").unwrap_or(false),
        would_block_count: row.try_get("would_block_count").unwrap_or(0),
        would_block_slugs: json_list("would_block_slugs").into_iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        created_at: row.try_get("created_at").ok(),
        updated_at: row.try_get("updated_at").ok(),
    }
}
