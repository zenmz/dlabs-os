use std::collections::{BTreeMap, HashMap};

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::Extension;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use dlabs_core::services::p2p_agent_service::AGENT_PROFILE_KEY;
use dlabs_core::services::p2p_service::effective_presence_url;
use dlabs_core::{
    P2pAgentService, PairingError, PairingHost, PairingJoinRequest, PairingSession, PairingStatus,
};
use serde::Serialize;
use serde_json::{json, Value};

use crate::locale::ResolvedLocale;
use crate::message::{ApiMessage, ValidationErrorResponse};
use crate::preferences::get_setting_json;
use crate::AppState;

const DELEGATE_ENABLED_KEY: &str = "dchat_ai_delegate_enabled";
const MAILBOX_COMPACT_DEFAULT_HOURS: u64 = 72;
const MAILBOX_WARNING_PENDING: usize = 100;
const MAILBOX_CRITICAL_PENDING: usize = 500;

fn ok_json(value: impl Serialize) -> Response {
    (StatusCode::OK, Json(value)).into_response()
}

fn error_json(status: StatusCode, message: impl std::fmt::Display) -> Response {
    (status, Json(json!({ "error": message.to_string() }))).into_response()
}

fn field_label(field: &str) -> String {
    field.replace(['_', '.'], " ")
}

fn validation_error(field: &str, message: String) -> Response {
    let mut errors = HashMap::new();
    errors.insert(field.to_string(), vec![message.clone()]);
    ValidationErrorResponse::new(message, errors).into_response()
}

fn required_error(field: &str) -> Response {
    validation_error(field, format!("The {} field is required.", field_label(field)))
}

fn format_error(field: &str) -> Response {
    validation_error(field, format!("The {} field format is invalid.", field_label(field)))
}

/// Trimmed string, with empty treated as absent; `None` for absent or null.
fn optional_string(payload: &Value, field: &str, max: usize) -> Result<Option<String>, Response> {
    match payload.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => {
            let value = raw.trim();
            if value.is_empty() {
                return Ok(None);
            }
            if value.chars().count() > max {
                return Err(validation_error(
                    field,
                    format!(
                        "The {} field must not be greater than {max} characters.",
                        field_label(field)
                    ),
                ));
            }
            Ok(Some(value.to_string()))
        }
        Some(_) => Err(validation_error(
            field,
            format!("The {} field must be a string.", field_label(field)),
        )),
    }
}

fn required_string(payload: &Value, field: &str, max: usize) -> Result<String, Response> {
    optional_string(payload, field, max)?.ok_or_else(|| required_error(field))
}

fn bool_like(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_i64() {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        },
        Value::String(s) => match s.as_str() {
            "0" => Some(false),
            "1" => Some(true),
            _ => None,
        },
        _ => None,
    }
}

fn optional_bool(payload: &Value, field: &str) -> Result<Option<bool>, Response> {
    match payload.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => bool_like(value).map(Some).ok_or_else(|| {
            validation_error(
                field,
                format!("The {} field must be true or false.", field_label(field)),
            )
        }),
    }
}

fn required_bool(payload: &Value, field: &str) -> Result<bool, Response> {
    optional_bool(payload, field)?.ok_or_else(|| required_error(field))
}

fn is_hex64(value: &str, lowercase_only: bool) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || (!lowercase_only && (b'A'..=b'F').contains(&b)))
}

fn required_hex64(payload: &Value, field: &str) -> Result<String, Response> {
    let value = required_string(payload, field, usize::MAX)?;
    if is_hex64(&value, true) { Ok(value) } else { Err(format_error(field)) }
}

/// Empty bodies are accepted as `{}` for endpoints whose fields are all optional.
fn body_object(body: &Bytes) -> Result<Value, Response> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|e| error_json(StatusCode::BAD_REQUEST, e))
}

fn setting_truthy(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty() && s != "0",
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// Human-readable byte size (`B`, `KB` with 1 decimal, `MB` with 2), trailing zeros dropped.
fn format_bytes(bytes: u64) -> String {
    let (value, decimals, unit) = match bytes {
        b if b < 1024 => return format!("{b} B"),
        b if b < 1_048_576 => (b as f64 / 1024.0, 1, "KB"),
        b => (b as f64 / 1_048_576.0, 2, "MB"),
    };
    let rounded = format!("{value:.decimals$}");
    let trimmed = rounded.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} {unit}")
}

async fn native_nickname(node: &dlabs_p2p::P2pHandle) -> String {
    match node.settings().presence_name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
        Some(name) => name,
        None => node.self_nickname().await.unwrap_or_default(),
    }
}

pub async fn get_info(State(state): State<AppState>) -> Response {
    let p2p = state.p2p_service();
    let (endpoint_id, daemon_base, status) = match &state.p2p_node {
        Some(node) => (
            node.endpoint_id().to_string(),
            format!("http://127.0.0.1:{}", state.config.ports.p2p),
            "online",
        ),
        None => (p2p.endpoint_id(), p2p.daemon_base.clone(), "offline"),
    };
    // Differs from daemon_base only when the browser reaches the node through a port mapping (Docker).
    let public_daemon_base = std::env::var("P2P_DAEMON_BASE_PUBLIC")
        .ok()
        .filter(|base| !base.is_empty())
        .unwrap_or_else(|| daemon_base.clone());
    (
        StatusCode::OK,
        Json(json!({
            "daemon_base": public_daemon_base.trim_end_matches('/'),
            "public_daemon_base": public_daemon_base.trim_end_matches('/'),
            "self_endpoint_id": endpoint_id,
            "status": status,
            "ice": ice_servers(&state).await,
        })),
    )
        .into_response()
}

/// Laravel `P2pService::iceServers()`: settings override or public STUN, plus coturn REST credentials when TURN is configured.
async fn ice_servers(state: &AppState) -> Vec<Value> {
    use base64::Engine;
    use hmac::{Hmac, Mac};

    let override_ice = match state.pool().await {
        Some(pool) => get_setting_json::<Value>(&pool, "p2p_config")
            .await
            .and_then(|config| config.get("ice").and_then(Value::as_array).cloned())
            .filter(|ice| !ice.is_empty()),
        None => None,
    };
    let mut servers = override_ice.unwrap_or_else(|| vec![json!({ "urls": "stun:stun.l.google.com:19302" })]);

    let turn_urls: Vec<String> = std::env::var("P2P_TURN_URLS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .collect();
    let secret = state.config.secrets.p2p_turn_secret.as_deref().unwrap_or_default();
    if !turn_urls.is_empty() && !secret.is_empty() {
        let ttl = std::env::var("P2P_TURN_TTL").ok().and_then(|v| v.parse::<i64>().ok()).unwrap_or(3600).max(60);
        let label = std::env::var("P2P_TURN_LABEL").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "dlabs".to_string());
        let username = format!("{}:{label}", chrono::Utc::now().timestamp() + ttl);
        if let Ok(mut mac) = Hmac::<sha1::Sha1>::new_from_slice(secret.as_bytes()) {
            mac.update(username.as_bytes());
            let credential = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
            servers.push(json!({ "urls": turn_urls, "username": username, "credential": credential }));
        }
    }
    servers
}

/// Laravel's display-name order: case-insensitive on `local_name ?? nickname ?? endpoint_id`.
fn sort_by_display_name(contacts: &mut [Value]) {
    contacts.sort_by_cached_key(|c| {
        ["local_name", "nickname", "endpoint_id"]
            .iter()
            .find_map(|key| c.get(*key).and_then(Value::as_str))
            .unwrap_or_default()
            .to_ascii_lowercase()
    });
}

fn invalid_endpoint_id() -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "message": "endpoint_id invalid" })),
    )
        .into_response()
}

/// Visible contacts only: stale ones are a display concern hidden here, never in callers that make decisions.
pub async fn list_contacts(State(state): State<AppState>) -> Response {
    let mut contacts: Vec<Value> = match &state.p2p_node {
        Some(node) => node.contact_list(false).await,
        None => state
            .p2p_service()
            .list_contacts(false)
            .into_iter()
            .map(|contact| serde_json::to_value(contact).unwrap_or(Value::Null))
            .collect(),
    };
    sort_by_display_name(&mut contacts);
    ok_json(contacts)
}

fn parse_search_query(query: &HashMap<String, String>) -> Result<(String, usize), Response> {
    let q = query.get("q").map(|q| q.trim()).unwrap_or_default();
    if q.chars().count() > 100 {
        return Err(validation_error(
            "q",
            "The q field must not be greater than 100 characters.".to_string(),
        ));
    }
    let limit = match query.get("limit").map(|l| l.trim()).filter(|l| !l.is_empty()) {
        None => 20,
        Some(raw) => {
            let Ok(limit) = raw.parse::<i64>() else {
                return Err(validation_error("limit", "The limit field must be an integer.".to_string()));
            };
            if limit < 1 {
                return Err(validation_error("limit", "The limit field must be at least 1.".to_string()));
            }
            if limit > 100 {
                return Err(validation_error(
                    "limit",
                    "The limit field must not be greater than 100.".to_string(),
                ));
            }
            limit.unsigned_abs() as usize
        }
    };
    Ok((q.to_string(), limit))
}

pub async fn search_contacts(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let (q, limit) = match parse_search_query(&query) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };
    let mut contacts: Vec<Value> = match &state.p2p_node {
        Some(node) => match node.contact_search(&q, limit).await {
            Ok(contacts) => contacts,
            Err(error) => return error_json(StatusCode::INTERNAL_SERVER_ERROR, error),
        },
        None => {
            let needle = q.to_lowercase();
            state
                .p2p_service()
                .list_contacts(false)
                .into_iter()
                .filter(|c| {
                    needle.is_empty()
                        || c.endpoint_id.to_lowercase().contains(&needle)
                        || [&c.name, &c.local_name]
                            .iter()
                            .any(|n| n.as_deref().is_some_and(|n| n.to_lowercase().contains(&needle)))
                })
                .take(limit)
                .map(|contact| serde_json::to_value(contact).unwrap_or(Value::Null))
                .collect()
        }
    };
    sort_by_display_name(&mut contacts);
    ok_json(contacts)
}

pub async fn add_contact(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let parsed = (|| {
        Ok::<_, Response>((
            required_hex64(&payload, "endpoint_id")?,
            optional_bool(&payload, "trusted")?.unwrap_or(false),
            optional_string(&payload, "qr_nonce", usize::MAX)?,
        ))
    })();
    let (endpoint_id, trusted, qr_nonce) = match parsed {
        Ok(values) => values,
        Err(response) => return response,
    };
    match &state.p2p_node {
        Some(node) => {
            if let Err(error) = node.contact_add(&endpoint_id, trusted, qr_nonce.as_deref()).await {
                return error_json(StatusCode::BAD_REQUEST, error);
            }
        }
        None => state.p2p_service().add_contact(endpoint_id.clone(), trusted, None),
    }
    ok_json(json!({ "endpoint_id": endpoint_id }))
}

pub async fn remove_contact(
    State(state): State<AppState>,
    locale: Option<Extension<ResolvedLocale>>,
    Path(endpoint_id): Path<String>,
) -> Response {
    if !is_hex64(&endpoint_id, true) {
        return invalid_endpoint_id();
    }
    let own_endpoint = match &state.p2p_node {
        Some(node) => node.endpoint_id().to_string(),
        None => state.p2p_service().endpoint_id(),
    };
    if endpoint_id == own_endpoint {
        const KEY: &str = "p2p.contact_self_removal";
        let locale = locale.as_ref().map_or("en", |Extension(l)| l.0.as_str());
        let message = state.i18n.translate_or_key(KEY, &BTreeMap::new(), locale);
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(ApiMessage::new(KEY, message))).into_response();
    }
    match &state.p2p_node {
        Some(node) => {
            if let Err(error) = node.contact_remove(&endpoint_id).await {
                return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
            }
        }
        None => {
            state.p2p_service().remove_contact(&endpoint_id);
        }
    }
    ok_json(json!({ "ok": true }))
}

pub async fn set_local_name(
    State(state): State<AppState>,
    Path(endpoint_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    if !is_hex64(&endpoint_id, true) {
        return invalid_endpoint_id();
    }
    let local_name = match optional_string(&payload, "local_name", 120) {
        Ok(name) => name,
        Err(response) => return response,
    };
    match &state.p2p_node {
        Some(node) => {
            if let Err(error) = node.contact_set_local_name(&endpoint_id, local_name.as_deref()).await {
                return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
            }
        }
        None => {
            state.p2p_service().set_local_name(&endpoint_id, local_name);
        }
    }
    ok_json(json!({ "ok": true }))
}

pub async fn get_pins(State(state): State<AppState>) -> Response {
    let pinned = match &state.p2p_node {
        Some(node) => node.pins_list().await,
        None => state.p2p_service().pins(),
    };
    ok_json(json!({ "pinned": pinned }))
}

pub async fn set_pin(
    State(state): State<AppState>,
    Path(endpoint_id): Path<String>,
    Json(payload): Json<Value>,
) -> Response {
    let pinned = match required_bool(&payload, "pinned") {
        Ok(pinned) => pinned,
        Err(response) => return response,
    };
    match &state.p2p_node {
        Some(node) => {
            if let Err(error) = node.pin_set(&endpoint_id, pinned).await {
                return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
            }
        }
        None => state.p2p_service().set_pin(endpoint_id, pinned),
    }
    ok_json(json!({ "ok": true }))
}

pub async fn issue_trust_qr_nonce(State(state): State<AppState>) -> Response {
    match &state.p2p_node {
        Some(node) => ok_json(node.issue_trust_qr_nonce().await),
        None => ok_json(state.p2p_service().issue_trust_qr_nonce()),
    }
}

pub async fn get_config(State(state): State<AppState>) -> Response {
    let Some(node) = &state.p2p_node else {
        return ok_json(state.p2p_service().config());
    };
    let settings = node.settings();
    ok_json(json!({
        "relay_url": settings.relay_url.clone().unwrap_or_default(),
        "presence_url": effective_presence_url(settings.presence_url.as_deref()),
        "nickname": native_nickname(node).await,
    }))
}

pub async fn update_config(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    if payload.get("relay_url").is_none() {
        return validation_error("relay_url", "The relay url field must be present.".to_string());
    }
    let parsed = (|| {
        Ok::<_, Response>((
            optional_string(&payload, "relay_url", 255)?,
            optional_string(&payload, "presence_url", 255)?,
            optional_string(&payload, "nickname", 60)?,
        ))
    })();
    let (relay_url, presence_url, nickname) = match parsed {
        Ok(values) => values,
        Err(response) => return response,
    };
    let Some(node) = &state.p2p_node else {
        return ok_json(state.p2p_service().update_config(payload));
    };

    let mut settings = node.settings();
    settings.relay_url = Some(relay_url.unwrap_or_default());
    settings.presence_url = Some(effective_presence_url(presence_url.as_deref()));
    let nickname_changed = nickname.is_some();
    if let Some(nickname) = nickname {
        settings.presence_name = Some(nickname);
    }
    if let Err(error) = node.save_settings(&settings) {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
    }
    if nickname_changed {
        let node = node.clone();
        // Pushing to pinned/LAN peers can take seconds; the nickname itself is already persisted.
        tokio::spawn(async move {
            if let Err(error) = node.refresh_nickname().await {
                tracing::warn!(%error, "p2p nickname refresh failed");
            }
        });
    }
    ok_json(json!({ "ok": true, "restart_required": true }))
}

const DELEGATE_KEY: &str = "dchat_ai_delegate";
const DELEGATE_MODES: [&str; 3] = ["off", "away", "always"];
const DELEGATE_ABOUT_MAX: usize = 2000;

/// `{mode, about, progress, timezone}` under `dchat_ai_delegate`; nodes that never chose a mode fall back to the legacy on/off flag.
async fn delegate_settings(pool: &dlabs_db::DbPool) -> (serde_json::Map<String, Value>, String) {
    let settings = match get_setting_json::<Value>(pool, DELEGATE_KEY).await {
        Some(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    let mode = match settings.get("mode").and_then(Value::as_str) {
        Some(mode) if DELEGATE_MODES.contains(&mode) => mode.to_string(),
        _ => {
            let legacy = get_setting_json::<Value>(pool, DELEGATE_ENABLED_KEY)
                .await
                .is_some_and(|value| setting_truthy(&value));
            if legacy { "away" } else { "off" }.to_string()
        }
    };
    (settings, mode)
}

fn delegate_view(settings: &serde_json::Map<String, Value>, mode: &str) -> Value {
    json!({
        "enabled": mode != "off",
        "mode": mode,
        "about": settings.get("about").and_then(Value::as_str).unwrap_or_default(),
        "progress": settings.get("progress").is_some_and(setting_truthy),
    })
}

pub async fn get_delegate_config(State(state): State<AppState>) -> Response {
    let Some(pool) = state.pool().await else {
        return ok_json(delegate_view(&serde_json::Map::new(), "off"));
    };
    let (settings, mode) = delegate_settings(&pool).await;
    ok_json(delegate_view(&settings, &mode))
}

fn is_timezone_name(tz: &str) -> bool {
    !tz.is_empty()
        && tz.len() <= 64
        && tz.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'))
}

pub async fn update_delegate_config(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let enabled = match optional_bool(&payload, "enabled") {
        Ok(enabled) => enabled,
        Err(response) => return response,
    };
    let progress = match optional_bool(&payload, "progress") {
        Ok(progress) => progress,
        Err(response) => return response,
    };
    let mode = match payload.get("mode") {
        None => None,
        Some(Value::String(m)) if DELEGATE_MODES.contains(&m.as_str()) => Some(m.clone()),
        Some(_) => return validation_error("mode", "The selected mode is invalid.".to_string()),
    };
    let about = match payload.get("about") {
        None => None,
        Some(Value::Null) => Some(String::new()),
        Some(Value::String(a)) if a.chars().count() <= DELEGATE_ABOUT_MAX => {
            Some(a.trim().chars().take(DELEGATE_ABOUT_MAX).collect::<String>())
        }
        Some(Value::String(_)) => {
            return validation_error(
                "about",
                format!("The about field must not be greater than {DELEGATE_ABOUT_MAX} characters."),
            );
        }
        Some(_) => return validation_error("about", "The about field must be a string.".to_string()),
    };
    let timezone = match payload.get("timezone") {
        None => None,
        Some(Value::String(tz)) if is_timezone_name(tz) => Some(tz.clone()),
        Some(_) => {
            return validation_error("timezone", "The timezone field must be a valid timezone.".to_string());
        }
    };
    let Some(pool) = state.pool().await else {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, "database unavailable");
    };

    let (mut settings, mut current) = delegate_settings(&pool).await;
    if let Some(enabled) = enabled
        && enabled != (current != "off")
    {
        current = if enabled { "away" } else { "off" }.to_string();
        settings.insert("mode".to_string(), json!(current));
    }
    if let Some(mode) = mode {
        settings.insert("mode".to_string(), json!(mode));
        current = mode;
    }
    if let Some(about) = about {
        settings.insert("about".to_string(), json!(about));
    }
    if let Some(progress) = progress {
        settings.insert("progress".to_string(), json!(progress));
    }
    if let Some(timezone) = timezone {
        settings.insert("timezone".to_string(), json!(timezone));
    }
    if let Err(error) = state.set_setting(&pool, DELEGATE_KEY, &Value::Object(settings.clone())).await {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
    }
    ok_json(delegate_view(&settings, &current))
}

pub async fn get_ca_status(State(state): State<AppState>) -> Response {
    match &state.p2p_node {
        Some(node) => ok_json(node.ca_status()),
        None => ok_json(state.p2p_service().ca_status()),
    }
}

pub async fn ca_issue(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let Some(node) = &state.p2p_node else {
        let label = payload
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("Node Certificate");
        return ok_json(state.p2p_service().ca_issue(label));
    };
    let member_endpoint_id = match required_hex64(&payload, "member_endpoint_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match node.ca_issue(&member_endpoint_id) {
        Ok(cert) => ok_json(json!({ "cert": cert })),
        Err(error) => error_json(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

fn validate_cert(payload: &Value) -> Result<Value, Response> {
    let Some(cert) = payload.get("cert").filter(|c| c.is_object()) else {
        return Err(required_error("cert"));
    };
    if !cert.get("payload").is_some_and(Value::is_object) {
        return Err(required_error("cert.payload"));
    }
    let payload_fields = &cert["payload"];
    required_string(payload_fields, "member_endpoint_id", usize::MAX)
        .map_err(|_| required_error("cert.payload.member_endpoint_id"))?;
    required_string(cert, "signature", usize::MAX).map_err(|_| required_error("cert.signature"))?;
    required_string(cert, "ca_pubkey", usize::MAX).map_err(|_| required_error("cert.ca_pubkey"))?;
    Ok(cert.clone())
}

pub async fn ca_import_cert(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let cert = match validate_cert(&payload) {
        Ok(cert) => cert,
        Err(response) => return response,
    };
    let Some(node) = &state.p2p_node else {
        return ok_json(state.p2p_service().ca_import_cert(&cert.to_string()));
    };
    match node.ca_import_cert(cert) {
        Ok(()) => ok_json(json!({ "ok": true })),
        Err(error) => error_json(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

pub async fn get_ca_trust_list(State(state): State<AppState>) -> Response {
    match &state.p2p_node {
        Some(node) => ok_json(json!({ "trusted_ca_pubkeys": node.ca_trust_list() })),
        None => ok_json(json!({ "trusted_cas": state.p2p_service().ca_trust_list() })),
    }
}

pub async fn ca_trust_add(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let ca_pubkey = match required_hex64(&payload, "ca_pubkey") {
        Ok(key) => key,
        Err(response) => return response,
    };
    match &state.p2p_node {
        Some(node) => {
            if let Err(error) = node.ca_trust_add(&ca_pubkey) {
                return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
            }
        }
        None => state.p2p_service().ca_trust_add(ca_pubkey),
    }
    ok_json(json!({ "ok": true }))
}

pub async fn ca_trust_remove(
    State(state): State<AppState>,
    Path(ca_pubkey): Path<String>,
) -> Response {
    let Some(node) = &state.p2p_node else {
        let removed = state.p2p_service().ca_trust_remove(&ca_pubkey);
        return ok_json(json!({ "ok": removed }));
    };
    match node.ca_trust_remove(&ca_pubkey) {
        Ok(()) => ok_json(json!({ "ok": true })),
        Err(error) => error_json(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

pub(crate) async fn stored_agent_profile(state: &AppState) -> Value {
    let stored = match state.pool().await {
        Some(pool) => get_setting_json::<Value>(&pool, AGENT_PROFILE_KEY).await,
        None => None,
    };
    P2pAgentService::local_profile_from_stored(stored)
}

pub async fn get_agent_profile(State(state): State<AppState>) -> Response {
    if state.p2p_node.is_none() {
        return ok_json(state.p2p_service().agent_profile());
    }
    ok_json(stored_agent_profile(&state).await)
}

fn validate_agent_profile(payload: &Value) -> Result<Value, Response> {
    let name = optional_string(payload, "name", 100)?;
    let role = optional_string(payload, "role", 50)?;
    let bio = optional_string(payload, "bio", 255)?;
    let capabilities = match payload.get("capabilities") {
        None | Some(Value::Null) => Value::Null,
        Some(Value::Array(items)) => {
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let field = format!("capabilities.{index}");
                let Value::String(raw) = item else {
                    return Err(validation_error(
                        &field,
                        format!("The {} field must be a string.", field_label(&field)),
                    ));
                };
                let value = raw.trim();
                if value.chars().count() > 50 {
                    return Err(validation_error(
                        &field,
                        format!(
                            "The {} field must not be greater than 50 characters.",
                            field_label(&field)
                        ),
                    ));
                }
                out.push(Value::String(value.to_string()));
            }
            Value::Array(out)
        }
        Some(_) => {
            return Err(validation_error(
                "capabilities",
                "The capabilities field must be an array.".to_string(),
            ));
        }
    };
    Ok(json!({ "name": name, "role": role, "capabilities": capabilities, "bio": bio }))
}

pub async fn update_agent_profile(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    if state.p2p_node.is_none() {
        return ok_json(state.p2p_service().update_agent_profile(payload));
    }
    let data = match validate_agent_profile(&payload) {
        Ok(data) => data,
        Err(response) => return response,
    };
    let Some(pool) = state.pool().await else {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, "database unavailable");
    };
    let current = stored_agent_profile(&state).await;
    let updated = P2pAgentService::apply_local_profile_update(&current, &data);
    if let Err(error) = state.set_setting(&pool, AGENT_PROFILE_KEY, &updated).await {
        return error_json(StatusCode::INTERNAL_SERVER_ERROR, error);
    }
    ok_json(updated)
}

pub async fn get_peer_agents(State(state): State<AppState>) -> Response {
    let Some(node) = &state.p2p_node else {
        let contacts = state.p2p_service().list_contacts(false);
        let peer_agents: Vec<_> = contacts.into_iter().filter(|c| c.role.is_some()).collect();
        return ok_json(json!({ "peer_agents": peer_agents }));
    };
    let contacts = node.contact_list(false).await;
    ok_json(P2pAgentService::peer_agents_from_contacts(
        &contacts,
        node.endpoint_id(),
    ))
}

pub async fn get_mailbox_diagnostics(State(state): State<AppState>) -> Response {
    let Some(node) = &state.p2p_node else {
        return ok_json(state.p2p_service().mailbox_diagnostics());
    };
    let stats = node.mailbox_disk_stats();
    let total = stats.outbox_count + stats.inbox_pending;
    let health = if total >= MAILBOX_CRITICAL_PENDING {
        "critical"
    } else if total >= MAILBOX_WARNING_PENDING {
        "warning"
    } else {
        "healthy"
    };
    ok_json(json!({
        "outbox_count": stats.outbox_count,
        "inbox_pending": stats.inbox_pending,
        "total_pending": total,
        "disk_bytes": stats.disk_bytes,
        "disk_formatted": format_bytes(stats.disk_bytes),
        "app_distribution": stats.app_distribution,
        "health": health,
        "checked_at": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
    }))
}

fn optional_hours(payload: &Value) -> Result<Option<u64>, Response> {
    const FIELD: &str = "max_age_hours";
    let hours = match payload.get(FIELD) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(_) => None,
    };
    let Some(hours) = hours else {
        return Err(validation_error(FIELD, "The max age hours field must be an integer.".to_string()));
    };
    if hours < 1 {
        return Err(validation_error(FIELD, "The max age hours field must be at least 1.".to_string()));
    }
    if hours > 720 {
        return Err(validation_error(
            FIELD,
            "The max age hours field must not be greater than 720.".to_string(),
        ));
    }
    Ok(Some(hours.unsigned_abs()))
}

pub async fn mailbox_compact(State(state): State<AppState>, body: Bytes) -> Response {
    let Some(node) = &state.p2p_node else {
        return ok_json(state.p2p_service().mailbox_compact());
    };
    let parsed = body_object(&body).and_then(|payload| {
        Ok((optional_hours(&payload)?, optional_bool(&payload, "dry_run")?))
    });
    let (hours, dry_run) = match parsed {
        Ok(values) => values,
        Err(response) => return response,
    };
    let dry_run = dry_run.unwrap_or(false);
    let report = node.mailbox_compact(hours.unwrap_or(MAILBOX_COMPACT_DEFAULT_HOURS), dry_run);
    ok_json(json!({
        "dry_run": dry_run,
        "files_removed": report.files_removed,
        "bytes_freed": report.bytes_freed,
        "bytes_freed_formatted": format_bytes(report.bytes_freed),
        "remaining_outbox": report.remaining_outbox,
        "remaining_inbox": report.remaining_inbox,
    }))
}

// --- P2P Pairing Subroutes ---

fn pairing_error(error: PairingError, invalid_status: StatusCode) -> Response {
    match error {
        PairingError::Invalid(message) => error_json(invalid_status, message),
        PairingError::Conflict(message) => error_json(StatusCode::BAD_REQUEST, message),
    }
}

pub async fn pairing_create(State(state): State<AppState>, body: Bytes) -> Response {
    let payload = match body_object(&body) {
        Ok(payload) => payload,
        Err(response) => return response,
    };
    let label = match payload.get("label") {
        None | Some(Value::Null) => None,
        Some(Value::String(label)) => Some(label.clone()),
        Some(other) => Some(other.to_string()),
    };
    let pairing = state.pairing_service();
    let Some(node) = &state.p2p_node else {
        return ok_json(pairing.create_session(pairing.facade_host(label), None));
    };
    let host = PairingHost {
        endpoint_id: node.endpoint_id().to_string(),
        name: native_nickname(node).await,
        ca_pubkey: node
            .ca_status()
            .get("ca_pubkey")
            .and_then(Value::as_str)
            .map(str::to_string),
        label,
    };
    let nonce = node
        .issue_trust_qr_nonce()
        .await
        .get("nonce")
        .and_then(Value::as_str)
        .map(str::to_string);
    (StatusCode::CREATED, Json(pairing.create_session(host, nonce))).into_response()
}

pub async fn pairing_show(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Response {
    match state.pairing_service().get_session(&token) {
        Some(session) => ok_json(session),
        None => error_json(StatusCode::NOT_FOUND, "Pairing session not found or expired."),
    }
}

fn parse_join(payload: &Value) -> Result<(String, PairingJoinRequest), Response> {
    let pin = optional_string(payload, "pin", usize::MAX)?;
    let token = optional_string(payload, "token", usize::MAX)?;
    let endpoint_id = required_string(payload, "endpoint_id", usize::MAX)?;
    let name = optional_string(payload, "name", 100)?;
    let device_name = optional_string(payload, "device_name", 100)?;
    let ca_pubkey = optional_string(payload, "ca_pubkey", usize::MAX)?;
    if ca_pubkey.as_deref().is_some_and(|key| !is_hex64(key, false)) {
        return Err(format_error("ca_pubkey"));
    }
    let Some(pin_or_token) = pin.or(token) else {
        return Err(error_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            "A 6-digit PIN or session token is required.",
        ));
    };
    // The endpoint format is checked by the service so malformed joins count against the attempt limit.
    Ok((
        pin_or_token,
        PairingJoinRequest {
            endpoint_id,
            name: name.or(device_name),
            ca_pubkey,
        },
    ))
}

pub async fn pairing_join(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let (pin_or_token, request) = match parse_join(&payload) {
        Ok(parsed) => parsed,
        Err(response) => return response,
    };
    let session = match state.pairing_service().join_session(&pin_or_token, request) {
        Ok(session) => session,
        Err(error) => return pairing_error(error, StatusCode::UNPROCESSABLE_ENTITY),
    };
    if let Some(node) = &state.p2p_node {
        let notice = json!({ "token": session.token, "client": session.client });
        if let Err(error) = node
            .mailbox_send(
                &session.host.endpoint_id,
                "dpairing",
                "request",
                &format!("pair:{}", session.token),
                &notice.to_string(),
            )
            .await
        {
            tracing::debug!(%error, "pairing request notice not sent");
        }
    }
    ok_json(session)
}

/// Approval side effects: trust the client's CA, add it as a trusted contact with its name, and notify it.
async fn apply_pairing_approval(state: &AppState, session: &PairingSession) {
    let Some(client) = &session.client else {
        return;
    };
    let Some(node) = &state.p2p_node else {
        let p2p = state.p2p_service();
        if let Some(ca_pubkey) = &client.ca_pubkey {
            p2p.ca_trust_add(ca_pubkey.clone());
        }
        p2p.add_contact(client.endpoint_id.clone(), true, Some(client.name.clone()));
        return;
    };
    if let Some(ca_pubkey) = &client.ca_pubkey
        && let Err(error) = node.ca_trust_add(ca_pubkey)
    {
        tracing::warn!(%error, "pairing: CA trust add failed");
    }
    if let Err(error) = node.contact_upsert(&client.endpoint_id, true).await {
        tracing::warn!(%error, "pairing: trusted contact upsert failed");
        return;
    }
    if !client.name.is_empty()
        && let Err(error) = node
            .contact_set_local_name(&client.endpoint_id, Some(&client.name))
            .await
    {
        tracing::warn!(%error, "pairing: local name update failed");
    }
    let notice = json!({ "token": session.token, "host": session.host });
    if let Err(error) = node
        .mailbox_send(
            &client.endpoint_id,
            "dpairing",
            "approved",
            &format!("pair:approved:{}", session.token),
            &notice.to_string(),
        )
        .await
    {
        tracing::debug!(%error, "pairing approval notice not sent");
    }
}

pub async fn pairing_confirm(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let parsed = required_string(&payload, "token", usize::MAX)
        .and_then(|token| Ok((token, required_bool(&payload, "approved")?)));
    let (token, approved) = match parsed {
        Ok(values) => values,
        Err(response) => return response,
    };
    let session = match state.pairing_service().confirm_session(&token, approved) {
        Ok(session) => session,
        Err(error) => return pairing_error(error, StatusCode::NOT_FOUND),
    };
    if session.status == PairingStatus::Approved {
        apply_pairing_approval(&state, &session).await;
    }
    ok_json(session)
}

pub async fn pairing_cancel(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let token = match payload.get("token") {
        Some(Value::String(token)) if !token.trim().is_empty() => token.trim().to_string(),
        Some(Value::Number(token)) => token.to_string(),
        _ => return error_json(StatusCode::UNPROCESSABLE_ENTITY, "Session token is required."),
    };
    state.pairing_service().cancel_session(&token);
    ok_json(json!({ "ok": true }))
}

pub async fn pairing_lan_neighbors(State(state): State<AppState>) -> Response {
    let Some(node) = &state.p2p_node else {
        return ok_json(json!({ "neighbors": [] }));
    };
    let contacts: HashMap<String, Value> = node
        .contact_list(true)
        .await
        .into_iter()
        .filter_map(|c| {
            let id = c.get("endpoint_id").and_then(Value::as_str)?.to_string();
            Some((id, c))
        })
        .collect();
    let now = chrono::Utc::now().timestamp();
    let neighbors: Vec<Value> = node
        .lan_neighbors()
        .await
        .into_iter()
        .map(|neighbor| {
            let endpoint_id = neighbor
                .get("endpoint_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let contact = contacts.get(&endpoint_id);
            let contact_str = |key: &str| {
                contact
                    .and_then(|c| c.get(key))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            };
            let name = neighbor
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| contact_str("local_name"))
                .or_else(|| contact_str("nickname"));
            json!({
                "endpoint_id": endpoint_id,
                "name": name,
                "last_seen": neighbor.get("last_seen").cloned().unwrap_or_else(|| json!(now)),
                "is_contact": contact.is_some(),
                "is_trusted": contact
                    .and_then(|c| c.get("trusted"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                "local_name": contact_str("local_name"),
            })
        })
        .collect();
    ok_json(json!({ "neighbors": neighbors }))
}
