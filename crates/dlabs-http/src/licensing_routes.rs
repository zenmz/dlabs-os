use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use dlabs_licensing::{
    CertStore, GateReadiness, GateSurfaces, LicenseDecision, LicenseService, LicenseStore, LicenseStoreError,
    RootPolicyStore,
};
use dlabs_plugin_host::capabilities::licensing::{LicenseFuture, LicenseResolver, LicenseStoreFuture};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

use crate::AppState;

/// `licensing.recovery_surfaces`: what stays open without a core license so it can be recovered.
pub const RECOVERY_SURFACES: &[&str] = &[
    "dmarket",
    "dmarket-catalog",
    "dmarket-governance",
    "dmarket-order-approval",
    "dmarket-release-publishing",
    "dmarket-reseller",
    "dmarket-reseller-admin",
    "dmarket-ops",
    "dsystem",
    "dchat",
    "metrics",
];

static MACHINE_ID: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| {
    let adapter = dlabs_keyvault::MachineIdResolver::detect();
    dlabs_keyvault::MachineIdResolver::normalized_id(adapter.as_ref())
        .map_err(|error| tracing::warn!(%error, "Machine id unreadable; trials are unverifiable"))
        .ok()
});

/// Trial service keyed on this machine's normalized id (resolved once per process) with the configured trial allowances.
pub fn machine_trial_service() -> dlabs_licensing::TrialService {
    match MACHINE_ID.as_ref() {
        Some(id) => dlabs_licensing::TrialService::new(id.clone()),
        None => dlabs_licensing::TrialService::with_unreadable_machine_id(),
    }
    .with_configured_trial_days()
}

/// `licensing.core_gate` from `LICENSING_CORE_GATE`, read with Laravel's `(bool) env()` semantics.
pub fn core_gate_enabled() -> bool {
    std::env::var("LICENSING_CORE_GATE").is_ok_and(|raw| {
        !matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "" | "0" | "false" | "(false)" | "null" | "(null)" | "empty" | "(empty)"
        )
    })
}

/// Plugin hostcall resolver: package license decisions plus the core license store (certs, root policy, overview, bundle import).
pub struct PackageLicenseResolver {
    pool: dlabs_db::DbPool,
    license: LicenseService,
    bundle_root: PathBuf,
    installed_root: PathBuf,
}

impl std::fmt::Debug for PackageLicenseResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackageLicenseResolver")
            .field("bundle_root", &self.bundle_root)
            .field("installed_root", &self.installed_root)
            .finish_non_exhaustive()
    }
}

impl PackageLicenseResolver {
    pub fn new(pool: dlabs_db::DbPool, roots: dlabs_config::PackageRoots<'_>) -> Self {
        Self {
            pool,
            license: LicenseService::new(machine_trial_service()),
            bundle_root: roots.bundle.to_path_buf(),
            installed_root: roots.installed.to_path_buf(),
        }
    }

    fn roots(&self) -> dlabs_config::PackageRoots<'_> {
        dlabs_config::PackageRoots::new(&self.bundle_root, &self.installed_root)
    }

    fn sqlite(&self) -> sqlx::SqlitePool {
        self.pool.inner().clone()
    }

    async fn manifest_license(&self, package_slug: &str) -> Option<Value> {
        for plugins_dir in self.roots().kind_dirs("plugins") {
            let Ok(mut entries) = tokio::fs::read_dir(plugins_dir).await else {
                continue;
            };
            while let Ok(Some(entry)) = entries.next_entry().await {
                let Ok(bytes) = tokio::fs::read(entry.path().join("manifest.json")).await else {
                    continue;
                };
                let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) else {
                    continue;
                };
                if manifest.get("slug").and_then(Value::as_str) == Some(package_slug) {
                    return manifest.get("license").filter(|license| !license.is_null()).cloned();
                }
            }
        }
        None
    }

    /// DMarket License Center: every entitlement, evaluated trials, freshness and gate readiness.
    async fn license_overview(&self) -> Result<Value, String> {
        let store = LicenseStore::new(self.sqlite());
        let now = chrono::Utc::now().timestamp();
        let licenses: Vec<Value> = store
            .entitlements()
            .await
            .map_err(|e| e.to_string())?
            .iter()
            .map(dlabs_licensing::EntitlementCacheRecord::to_value)
            .collect();
        let mut trials = Vec::new();
        for record in store.trials().await.map_err(|e| e.to_string())? {
            let evaluation = self.license.trial_service().evaluate_record(&record, now);
            let mut entry = json!({ "product_id": record.product_id });
            if let (Value::Object(map), Value::Object(eval)) = (&mut entry, evaluation.to_value()) {
                map.extend(eval);
            }
            trials.push(entry);
        }
        let freshness = store.freshness(now).await.map_err(|e| e.to_string())?;
        let gate = gate_readiness_summary(&self.pool, &self.license, installed_surfaces(self.roots())).await?;
        Ok(json!({
            "licenses": licenses,
            "trials": trials,
            "freshness": freshness,
            "gate_readiness": gate,
        }))
    }

    async fn bundle_import(&self, bundle: Value, held_payloads: Value) -> Result<Value, String> {
        let bundle: dlabs_licensing::LicenseBundle =
            serde_json::from_value(bundle).map_err(|e| format!("LicenseBundle is malformed: {e}"))?;
        let held: Vec<dlabs_licensing::LicensePayload> =
            serde_json::from_value(held_payloads).map_err(|e| format!("Held payloads are malformed: {e}"))?;
        let importer = dlabs_licensing::LicenseBundleImporter::new(self.sqlite(), RootPolicyStore::new(self.sqlite()));
        let outcome = importer
            .import(&bundle, &held, chrono::Utc::now().timestamp())
            .await
            .map_err(|e| e.to_string())?;
        Ok(json!({ "entitlement": outcome.record.to_value(), "changed": outcome.changed }))
    }
}

impl LicenseResolver for PackageLicenseResolver {
    fn package_decision<'a>(&'a self, package_slug: &'a str) -> LicenseFuture<'a> {
        Box::pin(async move {
            let license = self.manifest_license(package_slug).await;
            let store = LicenseStore::new(self.sqlite());
            self.license
                .package_status(&store, license.as_ref())
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn resolve_cert<'a>(&'a self, cert_id: &'a str) -> LicenseStoreFuture<'a, Option<Value>> {
        Box::pin(async move {
            let cert = CertStore::new(self.sqlite()).resolve_any(cert_id).await.map_err(|e| e.to_string())?;
            Ok(cert.map(|cert| cert.to_value()))
        })
    }

    fn revoked_cert_ids(&self) -> LicenseStoreFuture<'_, Vec<String>> {
        Box::pin(async move { CertStore::new(self.sqlite()).revoked_cert_ids().await.map_err(|e| e.to_string()) })
    }

    fn root_policy(&self, epoch: u32) -> LicenseStoreFuture<'_, Option<Value>> {
        Box::pin(async move {
            let policy = RootPolicyStore::new(self.sqlite()).for_epoch(epoch).await.map_err(|e| e.to_string())?;
            policy.map(|policy| serde_json::to_value(policy).map_err(|e| e.to_string())).transpose()
        })
    }

    fn overview(&self) -> LicenseStoreFuture<'_, Value> {
        Box::pin(self.license_overview())
    }

    fn import_bundle<'a>(&'a self, bundle: Value, held_payloads: Value) -> LicenseStoreFuture<'a, Value> {
        Box::pin(self.bundle_import(bundle, held_payloads))
    }

    /// Appends one signed issuer event; the pipeline checks the cert capability, signature, revocation and chain.
    fn issue_issuer_event<'a>(&'a self, event: Value) -> LicenseStoreFuture<'a, Value> {
        Box::pin(async move {
            let event: dlabs_licensing::license::IssuerEvent =
                serde_json::from_value(event).map_err(|e| format!("IssuerEvent is malformed: {e}"))?;
            let pipeline = dlabs_licensing::LicenseIngestPipeline::new(self.sqlite());
            let result = pipeline.ingest(&event).await.map_err(|e| e.to_string())?;
            serde_json::to_value(result).map_err(|e| e.to_string())
        })
    }
}

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub issuer: Option<String>,
}

async fn store(state: &AppState) -> Result<LicenseStore, Response> {
    match state.pool().await {
        Some(pool) => Ok(LicenseStore::new(pool.inner().clone())),
        None => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "message": "Database unavailable." })),
        )
            .into_response()),
    }
}

fn store_error(error: &LicenseStoreError) -> Response {
    tracing::error!(%error, "License store query failed");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "message": "Server Error" })),
    )
        .into_response()
}

fn decision_response(result: Result<LicenseDecision, LicenseStoreError>) -> Response {
    match result {
        Ok(decision) => (StatusCode::OK, Json(decision)).into_response(),
        Err(error) => store_error(&error),
    }
}

pub async fn get_status(State(state): State<AppState>) -> Response {
    let store = match store(&state).await {
        Ok(store) => store,
        Err(response) => return response,
    };
    let summary = match store.status_summary().await {
        Ok(summary) => summary,
        Err(error) => return store_error(&error),
    };
    let freshness = match store.freshness(chrono::Utc::now().timestamp()).await {
        Ok(freshness) => freshness,
        Err(error) => return store_error(&error),
    };

    let mut body = summary;
    body.insert("core_gate".into(), json!(core_gate_enabled()));
    body.insert("recovery_surfaces".into(), json!(RECOVERY_SURFACES));
    body.insert("freshness".into(), json!(freshness));
    (StatusCode::OK, Json(Value::Object(body))).into_response()
}

/// Installed plugin and widget slugs across the package roots, for the gate simulation.
pub fn installed_surfaces(roots: dlabs_config::PackageRoots<'_>) -> GateSurfaces {
    let slugs = |kind: &str| -> Vec<String> {
        crate::packages::manifest::scan_raw_packages(roots, kind)
            .into_iter()
            .filter_map(|(_, manifest)| manifest.get("slug").and_then(Value::as_str).map(str::to_string))
            .collect()
    };
    GateSurfaces { plugins: slugs("plugins"), widgets: slugs("widgets") }
}

pub(crate) fn gate_readiness<'a>(pool: &dlabs_db::DbPool, license: &'a LicenseService, surfaces: GateSurfaces) -> GateReadiness<'a> {
    GateReadiness::new(pool.inner().clone(), license, surfaces, RECOVERY_SURFACES, core_gate_enabled())
}

/// `GateReadiness::summary()`: today's observation (recorded once per day) plus the healthy-day streak.
pub async fn gate_readiness_summary(
    pool: &dlabs_db::DbPool,
    license: &LicenseService,
    surfaces: GateSurfaces,
) -> Result<Value, String> {
    gate_readiness(pool, license, surfaces).summary().await.map_err(|error| error.to_string())
}

/// [`gate_readiness_summary`] over this node's database, license service and installed packages.
pub async fn gate_readiness_summary_for_state(state: &AppState) -> Result<Value, String> {
    let pool = state.pool().await.ok_or_else(|| "Database unavailable.".to_string())?;
    gate_readiness_summary(&pool, &state.license_service, installed_surfaces(state.package_roots())).await
}

/// Records today's gate-readiness row (`GateReadiness::snapshotToday()`); POST because it mutates.
pub async fn create_snapshot(State(state): State<AppState>) -> Response {
    let Some(pool) = state.pool().await else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "message": "Database unavailable." }))).into_response();
    };
    match gate_readiness(&pool, &state.license_service, installed_surfaces(state.package_roots())).snapshot_today().await {
        Ok(snapshot) => (StatusCode::OK, Json(snapshot)).into_response(),
        Err(error) => store_error(&error),
    }
}

pub async fn get_entitlement(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
) -> Response {
    let store = match store(&state).await {
        Ok(store) => store,
        Err(response) => return response,
    };
    match store.entitlement_for(&product_id).await {
        Ok(Some(record)) => (StatusCode::OK, Json(record.to_value())).into_response(),
        Ok(None) => (
            StatusCode::OK,
            Json(json!({ "state": "absent", "product_id": product_id })),
        )
            .into_response(),
        Err(error) => store_error(&error),
    }
}

/// `LicenseService::status()`: never starts a trial.
pub async fn get_decision(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
) -> Response {
    let store = match store(&state).await {
        Ok(store) => store,
        Err(response) => return response,
    };
    decision_response(state.license_service().status(&store, &product_id).await)
}

/// `LicenseService::require()`: a trial may open the gate and is started here if offered.
pub async fn require_decision(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    // The custom header forces a CORS preflight so other origins cannot burn a trial.
    let is_xhr = headers
        .get("x-requested-with")
        .and_then(|v: &HeaderValue| v.to_str().ok())
        == Some("XMLHttpRequest");

    if !is_xhr {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "message": "License gate requests must come from this workspace."
            })),
        )
            .into_response();
    }

    let store = match store(&state).await {
        Ok(store) => store,
        Err(response) => return response,
    };
    decision_response(state.license_service().require(&store, &product_id, true).await)
}

pub async fn get_events(
    State(state): State<AppState>,
    Query(query): Query<EventsQuery>,
) -> Response {
    let Some(issuer) = query.issuer else {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "message": "Query param \"issuer\" is required." })),
        )
            .into_response();
    };

    let store = match store(&state).await {
        Ok(store) => store,
        Err(response) => return response,
    };
    match store.issuer_events(&issuer).await {
        Ok(events) => (StatusCode::OK, Json(Value::Array(events))).into_response(),
        Err(error) => store_error(&error),
    }
}

/// Shared handle for wiring the resolver into `PluginHostServices`.
pub fn package_license_resolver(pool: dlabs_db::DbPool, roots: dlabs_config::PackageRoots<'_>) -> Arc<dyn LicenseResolver> {
    Arc::new(PackageLicenseResolver::new(pool, roots))
}
