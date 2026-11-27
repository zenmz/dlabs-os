//! Public package SDK HTTP API (`/api/sdk/v1`): caller identification, capability gates, identity, settings and packages.

pub mod notify;

use crate::locale::ResolvedLocale;
use crate::message::ApiMessage;
use crate::router::AppState;
use crate::{licensing_routes, p2p_routes, preferences};
use axum::body::Bytes;
use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, delete, get, post, put};
use axum::{Extension, Json, Router};
use dlabs_config::PackageRoots;
use dlabs_plugin_host::sdk::{self as contract, Grants};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

/// Header naming the package a request comes from; self-declared, so it scopes honest callers rather than authenticating them.
pub const PACKAGE_HEADER: &str = "x-dlabsos-package";

const SETTING_MAX_BYTES: usize = 65536;

/// The package a request claims to come from via `X-DLabsOS-Package`.
#[derive(Debug, Clone)]
pub struct PackageCaller {
    pub slug: String,
    pub manifest: Value,
    pub grants: Grants,
}

/// Manifests of installed plugins and widgets keyed by slug, each with `kind`, `folder` and `protected`.
#[derive(Debug, Default)]
pub struct PackageManifests {
    all: BTreeMap<String, Value>,
}

impl PackageManifests {
    #[must_use]
    pub fn scan(roots: PackageRoots<'_>) -> Self {
        let mut all = BTreeMap::new();
        for root in roots.roots() {
            for (dir, kind) in [("plugins", "plugin"), ("widgets", "widget")] {
                let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
                    continue;
                };
                let mut folders: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                folders.sort();
                for folder in folders {
                    let Ok(raw) = std::fs::read_to_string(folder.join("manifest.json")) else {
                        continue;
                    };
                    let Ok(Value::Object(mut manifest)) = serde_json::from_str::<Value>(&raw) else {
                        continue;
                    };
                    let Some(slug) = manifest.get("slug").and_then(Value::as_str).map(ToString::to_string) else {
                        continue;
                    };
                    if all.contains_key(&slug) {
                        continue;
                    }
                    let protected = manifest.get("protected") == Some(&Value::Bool(true))
                        || (roots.is_split() && roots.in_bundle(&folder));
                    let folder_name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    manifest.entry("kind").or_insert_with(|| json!(kind));
                    manifest.entry("folder").or_insert_with(|| json!(folder_name));
                    manifest.insert("protected".to_string(), json!(protected));
                    all.insert(slug, Value::Object(manifest));
                }
            }
        }
        Self { all }
    }

    #[must_use]
    pub fn find(&self, slug: &str) -> Option<&Value> {
        self.all.get(slug)
    }

    pub fn slugs(&self) -> impl Iterator<Item = &String> {
        self.all.keys()
    }

    /// The fields any package may read about another one.
    #[must_use]
    pub fn public(&self, slug: &str) -> Option<Value> {
        const PUBLIC_FIELDS: [&str; 7] = ["slug", "name", "description", "icon", "version", "sdk", "permissions"];
        let manifest = self.find(slug)?;
        let mut public = Map::new();
        for field in PUBLIC_FIELDS {
            if let Some(value) = manifest.get(field) {
                public.insert(field.to_string(), value.clone());
            }
        }
        public.insert("kind".to_string(), manifest["kind"].clone());
        public.insert("protected".to_string(), manifest["protected"].clone());
        if let Some(surfaces) = manifest.get("surfaces").and_then(Value::as_array) {
            let surfaces = surfaces
                .iter()
                .map(|s| json!({ "id": s.get("id").cloned().unwrap_or(Value::Null), "kind": s.get("kind").cloned().unwrap_or(Value::Null) }))
                .collect();
            public.insert("surfaces".to_string(), Value::Array(surfaces));
        }
        Some(Value::Object(public))
    }
}

/// Routes nested under `/api/sdk/v1`.
pub fn router(state: AppState) -> Router<AppState> {
    const MANAGE: &str = "notifications.manage";
    const MESH: &str = "agents.mesh";
    let gate = |capability: &'static str, route: MethodRouter<AppState>| {
        route.route_layer(from_fn_with_state((state.clone(), capability), require_capability))
    };

    Router::new()
        .route("/identity", get(identity))
        .route("/settings/{key}", get(show_setting).put(update_setting).delete(destroy_setting))
        .route("/packages", get(list_packages))
        .route("/packages/{slug}", get(show_package))
        .route("/license/status", get(licensing_routes::get_status))
        .route(
            "/p2p/contacts",
            gate("p2p.contacts", get(p2p_routes::list_contacts))
                .merge(gate("p2p.contacts.write", post(p2p_routes::add_contact))),
        )
        .route("/p2p/contacts/search", gate("p2p.contacts", get(p2p_routes::search_contacts)))
        .route(
            "/p2p/contacts/{endpoint_id}/local-name",
            gate("p2p.contacts.write", put(p2p_routes::set_local_name)),
        )
        .route("/p2p/contacts/{endpoint_id}", gate("p2p.contacts.write", delete(p2p_routes::remove_contact)))
        .route("/appearance/skin", gate("appearance.write", put(preferences::update_skin)))
        .merge(crate::agent_mesh::sdk_routes(|route| gate(MESH, route)))
        .route("/notifications", post(notify::store).merge(gate(MANAGE, get(notify::index))))
        .route("/notifications/resolve", post(notify::resolve_request))
        .route("/notifications/feed", gate(MANAGE, get(notify::feed)))
        .route("/notifications/unread-count", gate(MANAGE, get(notify::unread_count)))
        .route("/notifications/read", gate(MANAGE, post(notify::read)))
        .route("/notifications/delete", gate(MANAGE, post(notify::delete)))
        .route("/notifications/delivered", gate(MANAGE, post(notify::delivered)))
        .route("/notifications/presence", post(notify::presence))
        .route("/notifications/os-status", gate(MANAGE, get(notify::os_status)))
        .route("/notifications/os-send", post(notify::os_send))
        .route("/notifications/ringtone-stop", post(notify::ringtone_stop))
        .route(
            "/notifications/prefs",
            gate(MANAGE, get(notify::show_prefs).put(notify::update_prefs)),
        )
        .layer(from_fn_with_state(state, identify_package))
}

/// Without the header the caller is the kernel and keeps full access (soft boundary).
async fn identify_package(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let slug = req
        .headers()
        .get(PACKAGE_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or_default()
        .to_string();
    if slug.is_empty() {
        return next.run(req).await;
    }

    let manifests = PackageManifests::scan(state.package_roots());
    let Some(manifest) = manifests.find(&slug) else {
        let locale = request_locale(&req);
        let short: String = slug.chars().take(64).collect();
        return api_error(&state, &locale, StatusCode::FORBIDDEN, "sdk.package_unknown", [("slug", json!(short))]);
    };
    let caller = PackageCaller { grants: contract::granted(manifest), manifest: manifest.clone(), slug };
    req.extensions_mut().insert(caller);
    next.run(req).await
}

async fn require_capability(
    State((state, capability)): State<(AppState, &'static str)>,
    req: Request,
    next: Next,
) -> Response {
    if let Some(caller) = req.extensions().get::<PackageCaller>()
        && !caller.grants.has(capability)
    {
        let locale = request_locale(&req);
        return api_error(
            &state,
            &locale,
            StatusCode::FORBIDDEN,
            "sdk.capability_missing",
            [("slug", json!(caller.slug)), ("capability", json!(capability))],
        );
    }
    next.run(req).await
}

fn request_locale(req: &Request) -> String {
    req.extensions().get::<ResolvedLocale>().map_or_else(|| "en".to_string(), |l| l.0.clone())
}

pub(crate) fn locale_of(locale: Option<&Extension<ResolvedLocale>>) -> &str {
    locale.map_or("en", |Extension(l)| l.0.as_str())
}

/// `{message, key, params}` error; `params` is `[]` when empty, as Laravel encodes an empty array.
pub(crate) fn api_error<const N: usize>(
    state: &AppState,
    locale: &str,
    status: StatusCode,
    key: &str,
    params: [(&str, Value); N],
) -> Response {
    let strings: BTreeMap<String, String> = params
        .iter()
        .map(|(k, v)| ((*k).to_string(), v.as_str().map_or_else(|| v.to_string(), ToString::to_string)))
        .collect();
    let message = state.i18n.translate_or_key(key, &strings, locale);
    let params = if N == 0 {
        Value::Array(Vec::new())
    } else {
        Value::Object(params.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    };
    (status, Json(ApiMessage::with_params(key, message, params))).into_response()
}

/// Laravel validation envelope: `message` is the first error, `errors` maps each field to its messages.
pub(crate) fn validation_error(errors: Vec<(String, String)>) -> Response {
    let first = errors.first().map(|(_, m)| m.clone()).unwrap_or_default();
    let message = match errors.len() {
        0 | 1 => first,
        2 => format!("{first} (and 1 more error)"),
        n => format!("{first} (and {} more errors)", n - 1),
    };
    let mut map: Map<String, Value> = Map::new();
    for (field, msg) in errors {
        match map.entry(field).or_insert_with(|| Value::Array(Vec::new())) {
            Value::Array(list) => list.push(Value::String(msg)),
            _ => unreachable!(),
        }
    }
    (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": message, "errors": map }))).into_response()
}

/// Request body as an object; an empty, non-JSON or non-object body reads as `{}` like Laravel's `$request->all()`.
pub(crate) fn body_object(body: &Bytes) -> Map<String, Value> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

pub(crate) fn database_unavailable() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "message": "Database unavailable." }))).into_response()
}

async fn identity(caller: Option<Extension<PackageCaller>>, locale: Option<Extension<ResolvedLocale>>) -> Response {
    let caller = caller.map(|Extension(c)| {
        json!({ "slug": c.slug, "legacy": c.grants.legacy, "capabilities": c.grants.capabilities })
    });
    Json(json!({
        "sdk_version": contract::SDK_VERSION,
        "kernel_version": dlabs_plugin_host::CURRENT_KERNEL_VERSION,
        "locale": locale_of(locale.as_ref()),
        "caller": caller,
    }))
    .into_response()
}

async fn list_packages(State(state): State<AppState>) -> Response {
    let manifests = PackageManifests::scan(state.package_roots());
    let list: Vec<Value> = manifests.slugs().filter_map(|slug| manifests.public(slug)).collect();
    Json(list).into_response()
}

async fn show_package(
    State(state): State<AppState>,
    locale: Option<Extension<ResolvedLocale>>,
    Path(slug): Path<String>,
) -> Response {
    match PackageManifests::scan(state.package_roots()).public(&slug) {
        Some(public) => Json(public).into_response(),
        None => {
            let short: String = slug.chars().take(64).collect();
            api_error(&state, locale_of(locale.as_ref()), StatusCode::NOT_FOUND, "sdk.package_unknown", [("slug", json!(short))])
        }
    }
}

fn setting_key(slug: &str, key: &str) -> Option<String> {
    let mut bytes = key.bytes();
    let valid = key.len() <= 64
        && matches!(bytes.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'));
    valid.then(|| format!("pkg:{slug}:{key}"))
}

/// Settings belong to the calling package, so a request without the package header has nothing to address.
fn setting_guard(
    state: &AppState,
    locale: &str,
    caller: Option<&PackageCaller>,
    key: &str,
) -> Result<String, Response> {
    let Some(caller) = caller else {
        return Err(api_error(state, locale, StatusCode::UNPROCESSABLE_ENTITY, "sdk.package_required", []));
    };
    setting_key(&caller.slug, key).ok_or_else(|| setting_error(state, locale, "sdk.setting_key_invalid", key))
}

fn setting_error(state: &AppState, locale: &str, error: &str, key: &str) -> Response {
    let short: String = key.chars().take(80).collect();
    api_error(
        state,
        locale,
        StatusCode::UNPROCESSABLE_ENTITY,
        error,
        [("key", json!(short)), ("max", json!(SETTING_MAX_BYTES))],
    )
}

async fn read_setting(pool: &dlabs_db::DbPool, key: &str) -> Value {
    match preferences::get_setting_raw(pool, key).await {
        Some(raw) => serde_json::from_str(&raw).unwrap_or(Value::String(raw)),
        None => Value::Null,
    }
}

async fn show_setting(
    State(state): State<AppState>,
    caller: Option<Extension<PackageCaller>>,
    locale: Option<Extension<ResolvedLocale>>,
    Path(key): Path<String>,
) -> Response {
    let locale = locale_of(locale.as_ref());
    let stored = match setting_guard(&state, locale, caller.as_deref(), &key) {
        Ok(stored) => stored,
        Err(response) => return response,
    };
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    Json(json!({ "key": key, "value": read_setting(&pool, &stored).await })).into_response()
}

async fn update_setting(
    State(state): State<AppState>,
    caller: Option<Extension<PackageCaller>>,
    locale: Option<Extension<ResolvedLocale>>,
    Path(key): Path<String>,
    body: Bytes,
) -> Response {
    let locale = locale_of(locale.as_ref());
    let mut body = body_object(&body);
    let Some(value) = body.remove("value") else {
        return validation_error(vec![("value".to_string(), "The value field must be present.".to_string())]);
    };
    let Some(caller) = caller.as_deref() else {
        return api_error(&state, locale, StatusCode::UNPROCESSABLE_ENTITY, "sdk.package_required", []);
    };
    if serde_json::to_string(&value).map_or(0, |s| s.len()) > SETTING_MAX_BYTES {
        return setting_error(&state, locale, "sdk.setting_too_large", &key);
    }
    let Some(stored) = setting_key(&caller.slug, &key) else {
        return setting_error(&state, locale, "sdk.setting_key_invalid", &key);
    };
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    if let Err(error) = state.set_setting(&pool, &stored, &value).await {
        tracing::error!(%error, key = %stored, "package setting not stored");
        return database_unavailable();
    }
    Json(json!({ "key": key, "value": read_setting(&pool, &stored).await })).into_response()
}

async fn destroy_setting(
    State(state): State<AppState>,
    caller: Option<Extension<PackageCaller>>,
    locale: Option<Extension<ResolvedLocale>>,
    Path(key): Path<String>,
) -> Response {
    let locale = locale_of(locale.as_ref());
    let stored = match setting_guard(&state, locale, caller.as_deref(), &key) {
        Ok(stored) => stored,
        Err(response) => return response,
    };
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    if let Err(error) = sqlx::query("DELETE FROM settings WHERE key = ?").bind(&stored).execute(pool.inner()).await {
        tracing::error!(%error, key = %stored, "package setting not deleted");
        return database_unavailable();
    }
    if let Some(manager) = &state.plugin_manager {
        manager.services().settings.write().await.remove(&stored);
    }
    Json(json!({ "ok": true })).into_response()
}

/// Query string as a map, for handlers that validate it themselves.
pub(crate) type QueryMap = HashMap<String, String>;
