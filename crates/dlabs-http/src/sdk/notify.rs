//! Core notifications: store, feed, read state, preferences and the `notification.created` broadcast.

use super::{PackageCaller, QueryMap, api_error, body_object, database_unavailable, locale_of, validation_error};
use crate::locale::ResolvedLocale;
use crate::os_notify::{self, OsNotice};
use crate::router::AppState;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use dlabs_db::DbPool;
use dlabs_i18n::I18n;
use serde_json::{Map, Value, json};
use sqlx::{QueryBuilder, Row, Sqlite};
use std::sync::Mutex;

pub const KEEP_READ_DAYS: i64 = 30;
pub const MAX_ROWS: i64 = 2000;
pub const LEVELS: [&str; 4] = ["info", "success", "warning", "error"];
pub const PRIORITIES: [&str; 3] = ["low", "normal", "high"];
pub const PREFS_KEY: &str = "notifications.prefs";

/// Feed pulls re-send this many seconds because ids are minted before the insert commits.
const LOOKBACK_SECS: i64 = 30;
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

type Errors = Vec<(String, String)>;

#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error("invalid notification")]
    Invalid(Errors),
    #[error(transparent)]
    Storage(#[from] sqlx::Error),
}

/// Validated fields of a notification; unknown body keys such as `source` are dropped.
#[derive(Debug, Default)]
struct Clean {
    kind: String,
    dedupe_key: Option<String>,
    group_key: Option<String>,
    title: Option<String>,
    body: Option<String>,
    title_key: Option<String>,
    body_key: Option<String>,
    params: Option<Value>,
    level: Option<String>,
    priority: Option<String>,
    icon: Option<String>,
    intent: Option<Value>,
    meta: Option<Value>,
}

fn now() -> DateTime<Utc> {
    Utc::now()
}

fn stamp(at: DateTime<Utc>) -> String {
    at.format(TIME_FORMAT).to_string()
}

fn iso(raw: Option<String>) -> Value {
    raw.and_then(|r| NaiveDateTime::parse_from_str(&r, TIME_FORMAT).ok())
        .map_or(Value::Null, |t| json!(t.and_utc().format("%Y-%m-%dT%H:%M:%S+00:00").to_string()))
}

/// Lowercase ULID, strictly increasing within this process so the feed cursor never skips a row.
#[must_use]
pub fn new_ulid() -> String {
    static LAST: Mutex<(u64, u128)> = Mutex::new((0, 0));
    const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let ms = u64::try_from(now().timestamp_millis()).unwrap_or(0) & 0xFFFF_FFFF_FFFF;
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (ms, random) = if ms <= last.0 {
        (last.0, (last.1 + 1) & ((1u128 << 80) - 1))
    } else {
        (ms, u128::from_be_bytes(*uuid::Uuid::new_v4().as_bytes()) >> 48)
    };
    *last = (ms, random);
    let value = (u128::from(ms) << 80) | random;
    (0..26).rev().map(|i| ALPHABET[((value >> (i * 5)) & 31) as usize] as char).collect()
}

/// Laravel's ConvertEmptyStringsToNull: an empty string counts as absent.
fn field<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    data.get(key).filter(|v| !v.is_null() && v.as_str() != Some(""))
}

fn string_field(data: &Map<String, Value>, key: &str, max: usize, errors: &mut Errors) -> Option<String> {
    let value = field(data, key)?;
    let Some(s) = value.as_str() else {
        errors.push((key.to_string(), format!("The {} field must be a string.", label(key))));
        return None;
    };
    if s.chars().count() > max {
        errors.push((key.to_string(), format!("The {} field must not be greater than {max} characters.", label(key))));
        return None;
    }
    Some(s.to_string())
}

fn is_array(value: &Value) -> bool {
    value.is_object() || value.is_array()
}

fn json_len(value: &Value) -> usize {
    serde_json::to_string(value).map_or(0, |s| s.len())
}

fn label(key: &str) -> String {
    key.replace(['_', '.'], " ")
}

fn check_json_size(key: &str, value: &Value, errors: &mut Errors) {
    if json_len(value) > 4096 {
        errors.push((key.to_string(), format!("{key} is larger than 4096 bytes.")));
    }
}

fn one_of(data: &Map<String, Value>, key: &str, allowed: &[&str], errors: &mut Errors) -> Option<String> {
    let value = field(data, key)?;
    match value.as_str().filter(|v| allowed.contains(v)) {
        Some(v) => Some(v.to_string()),
        None => {
            errors.push((key.to_string(), format!("The selected {} is invalid.", label(key))));
            None
        }
    }
}

fn is_kind(kind: &str) -> bool {
    let mut bytes = kind.bytes();
    matches!(bytes.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-'))
}

fn validate(data: &Map<String, Value>) -> Result<Clean, Errors> {
    let mut errors = Errors::new();
    let mut clean = Clean::default();

    match field(data, "kind") {
        None => errors.push(("kind".into(), "The kind field is required.".into())),
        Some(_) => {
            if let Some(kind) = string_field(data, "kind", 64, &mut errors) {
                if is_kind(&kind) {
                    clean.kind = kind;
                } else {
                    errors.push(("kind".into(), "The kind field format is invalid.".into()));
                }
            }
        }
    }
    clean.dedupe_key = string_field(data, "dedupe_key", 191, &mut errors);
    clean.group_key = string_field(data, "group_key", 191, &mut errors);
    clean.title = string_field(data, "title", 200, &mut errors);
    clean.body = string_field(data, "body", 1000, &mut errors);
    clean.title_key = string_field(data, "title_key", 191, &mut errors);
    clean.body_key = string_field(data, "body_key", 191, &mut errors);
    if field(data, "title").is_none() && field(data, "title_key").is_none() {
        errors.push(("title".into(), "The title field is required when title key is not present.".into()));
    }
    for key in ["params", "meta"] {
        if let Some(value) = field(data, key) {
            if is_array(value) {
                check_json_size(key, value, &mut errors);
            } else {
                errors.push((key.to_string(), format!("The {key} field must be an array.")));
            }
        }
    }
    clean.params = field(data, "params").filter(|v| is_array(v)).cloned();
    clean.meta = field(data, "meta").filter(|v| is_array(v)).cloned();
    if let Some(Value::Object(meta)) = &clean.meta
        && let Some(present) = field(meta, "present")
        && !present.as_str().is_some_and(|p| ["auto", "sound", "silent"].contains(&p))
    {
        errors.push(("meta.present".into(), "The selected meta.present is invalid.".into()));
    }
    clean.level = one_of(data, "level", &LEVELS, &mut errors);
    clean.priority = one_of(data, "priority", &PRIORITIES, &mut errors);
    clean.icon = string_field(data, "icon", 64, &mut errors);
    if let Some(intent) = field(data, "intent") {
        match intent.as_object() {
            Some(obj) => {
                match field(obj, "slug") {
                    None => errors.push(("intent.slug".into(), "The intent.slug field is required when intent is present.".into())),
                    Some(slug) if slug.as_str().is_none_or(|s| s.chars().count() > 64) => {
                        errors.push(("intent.slug".into(), "The intent.slug field must be a string of at most 64 characters.".into()));
                    }
                    Some(_) => {}
                }
                if let Some(args) = field(obj, "args") {
                    check_json_size("intent.args", args, &mut errors);
                }
                clean.intent = Some(intent.clone());
            }
            None if intent.is_array() => {
                errors.push(("intent.slug".into(), "The intent.slug field is required when intent is present.".into()));
            }
            None => errors.push(("intent".into(), "The intent field must be an array.".into())),
        }
    }

    if errors.is_empty() { Ok(clean) } else { Err(errors) }
}

/// Never fails: a notification that cannot be stored must not break the action that triggered it.
pub async fn send(state: &AppState, pool: &DbPool, source: &str, data: &Value) -> Option<Value> {
    match send_or_fail(state, pool, source, data).await {
        Ok(record) => record,
        Err(error) => {
            tracing::warn!(source, kind = ?data.get("kind"), %error, "notification not stored");
            None
        }
    }
}

/// Stores a notification and returns its payload; `None` means the dedupe key already exists.
pub async fn send_or_fail(state: &AppState, pool: &DbPool, source: &str, data: &Value) -> Result<Option<Value>, NotifyError> {
    let empty = Map::new();
    let clean = validate(data.as_object().unwrap_or(&empty)).map_err(NotifyError::Invalid)?;
    let id = new_ulid();
    let encode = |v: &Option<Value>| v.as_ref().map(Value::to_string);

    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO sdk_notifications (id, source, kind, dedupe_key, group_key, title, body, title_key, body_key, params, level, priority, icon, intent, meta, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(source)
    .bind(&clean.kind)
    .bind(&clean.dedupe_key)
    .bind(&clean.group_key)
    .bind(&clean.title)
    .bind(&clean.body)
    .bind(&clean.title_key)
    .bind(&clean.body_key)
    .bind(encode(&clean.params))
    .bind(clean.level.as_deref().unwrap_or("info"))
    .bind(clean.priority.as_deref().unwrap_or("normal"))
    .bind(&clean.icon)
    .bind(encode(&clean.intent))
    .bind(encode(&clean.meta))
    .bind(stamp(now()))
    .execute(pool.inner())
    .await?
    .rows_affected();

    if inserted == 0 {
        return Ok(None);
    }
    prune(pool).await?;
    broadcast(state, &id).await;
    let record = find(pool, &id, &state.i18n, "en").await?;
    if let Some(record) = record.as_ref() {
        deliver_os(state, pool, record).await;
    }
    Ok(record)
}

/// Marks the source's unread notification with this dedupe key read.
pub async fn resolve(pool: &DbPool, source: &str, dedupe_key: &str) -> Result<(), sqlx::Error> {
    mark_read_where(pool, source, "dedupe_key", dedupe_key).await
}

/// Marks every unread notification of a group read, e.g. all messages of a conversation the user just opened.
pub async fn resolve_group(pool: &DbPool, source: &str, group_key: &str) -> Result<(), sqlx::Error> {
    mark_read_where(pool, source, "group_key", group_key).await
}

async fn mark_read_where(pool: &DbPool, source: &str, column: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query(&format!(
        "UPDATE sdk_notifications SET read_at = ? WHERE source = ? AND {column} = ? AND read_at IS NULL"
    ))
    .bind(stamp(now()))
    .bind(source)
    .bind(value)
    .execute(pool.inner())
    .await?;
    Ok(())
}

pub async fn forget(pool: &DbPool, source: &str, dedupe_key: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sdk_notifications WHERE source = ? AND dedupe_key = ?")
        .bind(source)
        .bind(dedupe_key)
        .execute(pool.inner())
        .await?;
    Ok(())
}

async fn prune(pool: &DbPool) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sdk_notifications WHERE read_at IS NOT NULL AND read_at < ?")
        .bind(stamp(now() - Duration::days(KEEP_READ_DAYS)))
        .execute(pool.inner())
        .await?;
    let cutoff: Option<String> = sqlx::query_scalar("SELECT id FROM sdk_notifications ORDER BY id DESC LIMIT 1 OFFSET ?")
        .bind(MAX_ROWS)
        .fetch_optional(pool.inner())
        .await?;
    if let Some(cutoff) = cutoff {
        sqlx::query("DELETE FROM sdk_notifications WHERE id <= ?").bind(cutoff).execute(pool.inner()).await?;
    }
    Ok(())
}

/// Carries only the id: the channel is public, so listeners fetch the content from the feed.
async fn broadcast(state: &AppState, id: &str) {
    let data = json!({ "id": id });
    if let Some(bus) = &state.event_bus {
        bus.publish_raw("notification.created", data.clone());
    }
    state.broadcast("notifications", "notification.created", &data).await;
}

/// Quiet hours from the preferences: manual, an explicit `until`, or a schedule that may wrap midnight.
fn dnd_active(prefs: &Value, at: DateTime<Utc>) -> bool {
    let Some(dnd) = prefs.get("dnd") else {
        return false;
    };
    if dnd.get("manual").and_then(Value::as_bool).unwrap_or(false) {
        return true;
    }
    if let Some(until) = dnd.get("until").and_then(Value::as_str).filter(|u| !u.is_empty())
        && let Ok(until) = DateTime::parse_from_rfc3339(until)
        && at < until.with_timezone(&Utc)
    {
        return true;
    }
    let Some(schedule) = dnd.get("schedule") else {
        return false;
    };
    let from = schedule.get("from").and_then(Value::as_str).unwrap_or_default();
    let to = schedule.get("to").and_then(Value::as_str).unwrap_or_default();
    if !schedule.get("enabled").and_then(Value::as_bool).unwrap_or(false) || from.is_empty() || to.is_empty() || from == to {
        return false;
    }
    let hm = at.format("%H:%M").to_string();
    if from < to {
        hm.as_str() >= from && hm.as_str() < to
    } else {
        hm.as_str() >= from || hm.as_str() < to
    }
}

fn package_prefs(prefs: &Value, source: &str) -> Value {
    prefs.get("packages").and_then(|p| p.get(source)).cloned().unwrap_or(Value::Null)
}

fn flag(value: &Value, key: &str, fallback: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

/// A notification the owner already saw or heard in a focused page is not repeated on the OS.
fn os_gate(record: &Value, prefs: &Value, focused: bool, at: DateTime<Utc>) -> bool {
    if focused {
        return false;
    }
    let source = record.get("source").and_then(Value::as_str).unwrap_or("kernel");
    let kind = record.get("kind").and_then(Value::as_str).unwrap_or("info");
    let package = package_prefs(prefs, source);
    if !flag(&package, "enabled", true) {
        return false;
    }
    if let Some(enabled) = package.get("kinds").and_then(|k| k.get(kind)).and_then(Value::as_bool)
        && !enabled
    {
        return false;
    }
    match record.get("meta").and_then(|m| m.get("present")).and_then(Value::as_str) {
        Some("silent" | "sound") => return false,
        _ => {}
    }
    if dnd_active(prefs, at) {
        let high = record.get("priority").and_then(Value::as_str) == Some("high");
        let allow_high = prefs.get("dnd").and_then(|d| d.get("allow_high")).and_then(Value::as_bool).unwrap_or(true);
        if !(high && allow_high) {
            return false;
        }
    }
    flag(prefs, "os", true) && flag(&package, "os", true)
}

/// Sound follows the same rules, except a `present: "sound"` notification is allowed to play chime only.
fn wants_sound(record: &Value, prefs: &Value, focused: bool, at: DateTime<Utc>) -> bool {
    if focused {
        return false;
    }
    if record.get("meta").and_then(|m| m.get("present")).and_then(Value::as_str) == Some("silent") {
        return false;
    }
    let source = record.get("source").and_then(Value::as_str).unwrap_or("kernel");
    let kind = record.get("kind").and_then(Value::as_str).unwrap_or("info");
    let package = package_prefs(prefs, source);
    if !flag(&package, "enabled", true) {
        return false;
    }
    if let Some(enabled) = package.get("kinds").and_then(|k| k.get(kind)).and_then(Value::as_bool)
        && !enabled
    {
        return false;
    }
    if dnd_active(prefs, at) {
        let high = record.get("priority").and_then(Value::as_str) == Some("high");
        let allow_high = prefs.get("dnd").and_then(|d| d.get("allow_high")).and_then(Value::as_bool).unwrap_or(true);
        if !(high && allow_high) {
            return false;
        }
    }
    flag(prefs, "sound", true) && flag(&package, "sound", true)
}

/// The click target of a banner: the workspace with the notification's intent, so a click opens the app there.
fn click_url(state: &AppState, record: &Value) -> Option<String> {
    let intent = record.get("intent").filter(|i| !i.is_null())?;
    let encoded = serde_json::to_string(intent).ok()?;
    Some(format!(
        "http://127.0.0.1:{}/?intent={}",
        state.config.ports.core,
        urlencode(&encoded)
    ))
}

fn urlencode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Shows the notification on the OS when no page is focused and the preferences allow it.
async fn deliver_os(state: &AppState, pool: &DbPool, record: &Value) {
    let at = now();
    let focused = os_notify::browser_focused();
    let prefs = prefs(pool).await;
    let show = os_gate(record, &prefs, focused, at);
    let sound = wants_sound(record, &prefs, focused, at);
    if !show && !sound {
        return;
    }
    let is_call = record.get("kind").and_then(Value::as_str) == Some("call");
    let notifier = os_notify::notifier();
    if show {
        notifier.send(&OsNotice {
            title: record
                .get("resolved_title")
                .and_then(Value::as_str)
                .or_else(|| record.get("title").and_then(Value::as_str))
                .unwrap_or_default()
                .to_string(),
            subtitle: None,
            body: record
                .get("resolved_body")
                .and_then(Value::as_str)
                .or_else(|| record.get("body").and_then(Value::as_str))
                .map(ToString::to_string),
            click_url: click_url(state, record),
            tag: record.get("group_key").and_then(Value::as_str).map(|g| format!("{g}")),
            sound,
            is_call,
        });
    }
    if is_call {
        notifier.ring();
    } else if sound {
        notifier.chime();
    }
}

const COLUMNS: &str = "id, source, kind, dedupe_key, group_key, title, body, title_key, body_key, params, level, priority, icon, intent, meta, created_at, read_at, delivered_at";

/// Translated key, falling back to the raw text when the key is missing or unknown.
fn resolved_text(i18n: &I18n, locale: &str, key: Option<String>, fallback: Option<String>, params: &Value) -> String {
    let Some(key) = key.filter(|k| !k.is_empty()) else {
        return fallback.unwrap_or_default();
    };
    let values: std::collections::BTreeMap<String, String> = params
        .as_object()
        .map(|map| {
            map.iter()
                .map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), ToString::to_string)))
                .collect()
        })
        .unwrap_or_default();
    match i18n.translate(&key, &values, locale) {
        Ok(text) if text != key => text,
        _ => fallback.filter(|f| !f.is_empty()).unwrap_or(key),
    }
}

fn payload(row: &sqlx::sqlite::SqliteRow, i18n: &I18n, locale: &str) -> Value {
    let text = |c: &str| row.try_get::<Option<String>, _>(c).ok().flatten();
    let decoded = |c: &str| text(c).and_then(|raw| serde_json::from_str::<Value>(&raw).ok()).unwrap_or(Value::Null);
    let params = decoded("params");
    json!({
        "resolved_title": resolved_text(i18n, locale, text("title_key"), text("title"), &params),
        "resolved_body": resolved_text(i18n, locale, text("body_key"), text("body"), &params),
        "id": text("id"),
        "source": text("source"),
        "kind": text("kind"),
        "dedupe_key": text("dedupe_key"),
        "group_key": text("group_key"),
        "title": text("title"),
        "body": text("body"),
        "title_key": text("title_key"),
        "body_key": text("body_key"),
        "params": decoded("params"),
        "level": text("level"),
        "priority": text("priority"),
        "icon": text("icon"),
        "intent": decoded("intent"),
        "meta": decoded("meta"),
        "created_at": iso(text("created_at")),
        "read_at": iso(text("read_at")),
        "delivered_at": iso(text("delivered_at")),
    })
}

async fn find(pool: &DbPool, id: &str, i18n: &I18n, locale: &str) -> Result<Option<Value>, sqlx::Error> {
    let row = sqlx::query(&format!("SELECT {COLUMNS} FROM sdk_notifications WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool.inner())
        .await?;
    Ok(row.as_ref().map(|row| payload(row, i18n, locale)))
}

async fn unread(pool: &DbPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM sdk_notifications WHERE read_at IS NULL").fetch_one(pool.inner()).await
}

fn caller_source(caller: Option<&Extension<PackageCaller>>) -> String {
    caller.map_or_else(|| "kernel".to_string(), |Extension(c)| c.slug.clone())
}

fn storage_failed(error: &sqlx::Error) -> Response {
    tracing::error!(%error, "notification query failed");
    database_unavailable()
}

fn size_26(key: &str, value: &str, errors: &mut Errors) -> bool {
    let ok = value.chars().count() == 26;
    if !ok {
        errors.push((key.to_string(), format!("The {} field must be 26 characters.", label(key))));
    }
    ok
}

/// The source comes from the package header (or `kernel`), never from the body.
pub async fn store(
    State(state): State<AppState>,
    caller: Option<Extension<PackageCaller>>,
    locale: Option<Extension<ResolvedLocale>>,
    body: Bytes,
) -> Response {
    let data = Value::Object(body_object(&body));
    if let Err(errors) = validate(data.as_object().unwrap_or(&Map::new())) {
        return validation_error(errors);
    }
    let unavailable = |state: &AppState| {
        api_error(state, locale_of(locale.as_ref()), StatusCode::SERVICE_UNAVAILABLE, "sdk.notification_unavailable", [])
    };
    let Some(pool) = state.pool().await else {
        return unavailable(&state);
    };
    match send_or_fail(&state, &pool, &caller_source(caller.as_ref()), &data).await {
        Ok(Some(record)) => (StatusCode::CREATED, Json(json!({ "id": record["id"], "created": true }))).into_response(),
        Ok(None) => Json(json!({ "id": null, "created": false })).into_response(),
        Err(NotifyError::Invalid(errors)) => validation_error(errors),
        Err(NotifyError::Storage(error)) => {
            tracing::error!(%error, "notification not stored");
            unavailable(&state)
        }
    }
}

pub async fn resolve_request(
    State(state): State<AppState>,
    caller: Option<Extension<PackageCaller>>,
    body: Bytes,
) -> Response {
    let data = body_object(&body);
    let source = caller_source(caller.as_ref());
    let mut errors = Errors::new();
    let dedupe = string_field(&data, "dedupe_key", 191, &mut errors);
    let group = string_field(&data, "group_key", 191, &mut errors);
    if field(&data, "dedupe_key").is_none() && field(&data, "group_key").is_none() {
        errors.push(("dedupe_key".into(), "The dedupe key field is required when group key is not present.".into()));
        errors.push(("group_key".into(), "The group key field is required when dedupe key is not present.".into()));
    }
    if !errors.is_empty() {
        return validation_error(errors);
    }
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    if let Some(dedupe) = dedupe
        && let Err(error) = resolve(&pool, &source, &dedupe).await
    {
        return storage_failed(&error);
    }
    if let Some(group) = group
        && let Err(error) = resolve_group(&pool, &source, &group).await
    {
        return storage_failed(&error);
    }
    Json(json!({ "ok": true })).into_response()
}

/// Boot (no `after`) gets the newest missed rows; later pulls also re-send the last LOOKBACK_SECS seconds.
pub async fn feed(
    State(state): State<AppState>,
    locale: Option<Extension<ResolvedLocale>>,
    Query(query): Query<QueryMap>,
) -> Response {
    let locale = locale_of(locale.as_ref()).to_string();
    let mut errors = Errors::new();
    let after = query
        .get("after")
        .filter(|a| !a.is_empty())
        .filter(|a| size_26("after", a, &mut errors))
        .map(|a| a.to_lowercase());
    if !errors.is_empty() {
        return validation_error(errors);
    }
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    let result: Result<Value, sqlx::Error> = async {
        let (items, cursor) = match &after {
            None => {
                let rows = sqlx::query(&format!(
                    "SELECT {COLUMNS} FROM sdk_notifications WHERE delivered_at IS NULL AND read_at IS NULL AND created_at >= ? ORDER BY id DESC LIMIT 50"
                ))
                .bind(stamp(now() - Duration::days(1)))
                .fetch_all(pool.inner())
                .await?;
                let items: Vec<Value> = rows.iter().rev().map(|r| payload(r, &state.i18n, &locale)).collect();
                let cursor: Option<String> =
                    sqlx::query_scalar("SELECT MAX(id) FROM sdk_notifications").fetch_one(pool.inner()).await?;
                (items, json!(cursor))
            }
            Some(after) => {
                let rows = sqlx::query(&format!(
                    "SELECT {COLUMNS} FROM sdk_notifications WHERE id > ? OR created_at >= ? ORDER BY id LIMIT 100"
                ))
                .bind(after)
                .bind(stamp(now() - Duration::seconds(LOOKBACK_SECS)))
                .fetch_all(pool.inner())
                .await?;
                let newest = rows.iter().filter_map(|r| r.try_get::<String, _>("id").ok()).max().unwrap_or_default();
                let items: Vec<Value> = rows.iter().map(|r| payload(r, &state.i18n, &locale)).collect();
                (items, json!(newest.max(after.clone())))
            }
        };
        Ok(json!({
            "items": items,
            "cursor": cursor,
            "unread": unread(&pool).await?,
            "browser_focused": os_notify::browser_focused(),
            "prefs": prefs(&pool).await,
        }))
    }
    .await;
    result.map_or_else(|e| storage_failed(&e), |body| Json(body).into_response())
}

fn as_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_i64() {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        },
        Value::String(s) => match s.as_str() {
            "0" | "false" => Some(false),
            "1" | "true" => Some(true),
            _ => None,
        },
        _ => None,
    }
}

fn bool_error(key: &str) -> (String, String) {
    (key.to_string(), format!("The {key} field must be true or false."))
}

pub async fn index(
    State(state): State<AppState>,
    locale: Option<Extension<ResolvedLocale>>,
    Query(query): Query<QueryMap>,
) -> Response {
    let locale = locale_of(locale.as_ref()).to_string();
    let mut errors = Errors::new();
    let text = |k: &str| query.get(k).filter(|v| !v.is_empty());
    let source = text("source").cloned();
    if source.as_ref().is_some_and(|s| s.chars().count() > 64) {
        errors.push(("source".into(), "The source field must not be greater than 64 characters.".into()));
    }
    let unread_only = match text("unread").map(|v| as_bool(&json!(v))) {
        None => false,
        Some(Some(b)) => b,
        Some(None) => {
            errors.push(bool_error("unread"));
            false
        }
    };
    let before = text("before").filter(|b| size_26("before", b, &mut errors)).cloned();
    let limit = match text("limit").map(|l| l.parse::<i64>()) {
        None => 50,
        Some(Ok(l)) if (1..=200).contains(&l) => l,
        Some(_) => {
            errors.push(("limit".into(), "The limit field must be an integer between 1 and 200.".into()));
            50
        }
    };
    if !errors.is_empty() {
        return validation_error(errors);
    }
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    let mut q = QueryBuilder::<Sqlite>::new(format!("SELECT {COLUMNS} FROM sdk_notifications WHERE 1 = 1"));
    if let Some(source) = source {
        q.push(" AND source = ").push_bind(source);
    }
    if unread_only {
        q.push(" AND read_at IS NULL");
    }
    if let Some(before) = before {
        q.push(" AND id < ").push_bind(before);
    }
    q.push(" ORDER BY id DESC LIMIT ").push_bind(limit);
    match q.build().fetch_all(pool.inner()).await {
        Ok(rows) => Json(json!({
            "items": rows.iter().map(|r| payload(r, &state.i18n, &locale)).collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(error) => storage_failed(&error),
    }
}

async fn count_response(pool: &DbPool) -> Response {
    match unread(pool).await {
        Ok(count) => Json(json!({ "count": count })).into_response(),
        Err(error) => storage_failed(&error),
    }
}

pub async fn unread_count(State(state): State<AppState>) -> Response {
    match state.pool().await {
        Some(pool) => count_response(&pool).await,
        None => database_unavailable(),
    }
}

fn id_list(data: &Map<String, Value>, max: usize, errors: &mut Errors) -> Option<Vec<String>> {
    let value = field(data, "ids")?;
    let Some(list) = value.as_array() else {
        errors.push(("ids".into(), "The ids field must be an array.".into()));
        return None;
    };
    if list.len() > max {
        errors.push(("ids".into(), format!("The ids field must not have more than {max} items.")));
        return None;
    }
    let mut ids = Vec::with_capacity(list.len());
    for (i, id) in list.iter().enumerate() {
        match id.as_str() {
            Some(s) if size_26(&format!("ids.{i}"), s, errors) => ids.push(s.to_string()),
            Some(_) => {}
            None => errors.push((format!("ids.{i}"), format!("The ids.{i} field must be a string."))),
        }
    }
    (!list.is_empty()).then_some(ids)
}

/// `all: true` (optionally narrowed by `source`) or an explicit `ids` list; nothing else touches rows.
fn selection(data: &Map<String, Value>) -> Result<(Option<Vec<String>>, Option<String>), Errors> {
    let mut errors = Errors::new();
    let ids = id_list(data, 500, &mut errors);
    let all = match field(data, "all") {
        None => None,
        Some(v) => {
            let parsed = as_bool(v);
            if parsed.is_none() {
                errors.push(bool_error("all"));
            }
            parsed
        }
    };
    let source = string_field(data, "source", 64, &mut errors);
    if ids.is_none() && all.is_none() && field(data, "ids").is_none() {
        errors.push(("ids".into(), "The ids field is required when all is not present.".into()));
        errors.push(("all".into(), "The all field is required when ids is not present.".into()));
    } else if errors.is_empty() && ids.is_none() && all != Some(true) {
        errors.push(("all".into(), "The all field must be accepted.".into()));
    }
    if errors.is_empty() { Ok((ids, source)) } else { Err(errors) }
}

fn push_selection(q: &mut QueryBuilder<'_, Sqlite>, ids: Option<Vec<String>>, source: Option<String>) {
    if let Some(ids) = ids {
        q.push(" AND id IN (");
        let mut list = q.separated(", ");
        for id in ids {
            list.push_bind(id);
        }
        q.push(")");
    }
    if let Some(source) = source {
        q.push(" AND source = ").push_bind(source);
    }
}

async fn apply_selection(state: &AppState, body: &Bytes, sql: &str, bind_now: bool) -> Response {
    let (ids, source) = match selection(&body_object(body)) {
        Ok(selected) => selected,
        Err(errors) => return validation_error(errors),
    };
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    let mut q = QueryBuilder::<Sqlite>::new(sql);
    if bind_now {
        q.push_bind(stamp(now())).push(" WHERE read_at IS NULL");
    } else {
        q.push(" WHERE 1 = 1");
    }
    push_selection(&mut q, ids, source);
    if let Err(error) = q.build().execute(pool.inner()).await {
        return storage_failed(&error);
    }
    count_response(&pool).await
}

pub async fn read(State(state): State<AppState>, body: Bytes) -> Response {
    apply_selection(&state, &body, "UPDATE sdk_notifications SET read_at = ", true).await
}

pub async fn delete(State(state): State<AppState>, body: Bytes) -> Response {
    apply_selection(&state, &body, "DELETE FROM sdk_notifications", false).await
}

pub async fn delivered(State(state): State<AppState>, body: Bytes) -> Response {
    let data = body_object(&body);
    let mut errors = Errors::new();
    let ids = id_list(&data, 200, &mut errors);
    if ids.is_none() && errors.is_empty() {
        errors.push(("ids".into(), "The ids field is required.".into()));
    }
    let Some(ids) = ids.filter(|_| errors.is_empty()) else {
        return validation_error(errors);
    };
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    let mut q = QueryBuilder::<Sqlite>::new("UPDATE sdk_notifications SET delivered_at = ");
    q.push_bind(stamp(now())).push(" WHERE delivered_at IS NULL");
    push_selection(&mut q, Some(ids), None);
    match q.build().execute(pool.inner()).await {
        Ok(_) => Json(json!({ "ok": true })).into_response(),
        Err(error) => storage_failed(&error),
    }
}

fn prefs_defaults() -> Value {
    json!({
        "toast": true,
        "os": true,
        "sound": true,
        "dnd": { "manual": false, "until": null, "schedule": { "enabled": false, "from": "22:00", "to": "07:00" }, "allow_high": true },
        "packages": {},
    })
}

fn is_empty_array(value: &Value) -> bool {
    matches!(value, Value::Object(m) if m.is_empty()) || matches!(value, Value::Array(a) if a.is_empty())
}

/// An empty array (`{}`/`[]` from JSON) changes nothing instead of wiping the section.
fn merge(base: &mut Value, over: Value) {
    let (Value::Object(base), Value::Object(over)) = (base, over) else {
        return;
    };
    for (key, value) in over {
        match base.get_mut(&key) {
            Some(slot) if is_array(slot) && is_array(&value) => {
                if is_empty_array(&value) {
                    continue;
                }
                if slot.is_object() && value.is_object() {
                    merge(slot, value);
                } else {
                    *slot = value;
                }
            }
            _ => {
                base.insert(key, value);
            }
        }
    }
}

/// Unknown keys are dropped; `packages` and `kinds` are open maps whose entries are validated separately.
fn known(changes: &Map<String, Value>, shape: &Map<String, Value>) -> Map<String, Value> {
    changes
        .iter()
        .filter(|(key, _)| shape.is_empty() || shape.contains_key(*key))
        .map(|(key, value)| {
            let value = match (value, shape.get(key)) {
                (Value::Object(inner), Some(Value::Object(sub))) if !sub.is_empty() => Value::Object(known(inner, sub)),
                _ => value.clone(),
            };
            (key.clone(), value)
        })
        .collect()
}

fn is_hour_minute(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && b[..2].iter().chain(&b[3..]).all(u8::is_ascii_digit)
        && (&value[..2] < "24")
        && (&value[3..] < "60")
}

fn is_date(value: &str) -> bool {
    DateTime::parse_from_rfc3339(value).is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S").is_ok()
        || NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M").is_ok()
        || chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

fn check_bools(map: &Map<String, Value>, prefix: &str, keys: &[&str], errors: &mut Errors) {
    for key in keys {
        if let Some(value) = map.get(*key)
            && as_bool(value).is_none()
        {
            errors.push(bool_error(&format!("{prefix}{key}")));
        }
    }
}

fn check_object<'a>(map: &'a Map<String, Value>, key: &str, path: &str, errors: &mut Errors) -> Option<&'a Map<String, Value>> {
    let value = map.get(key)?;
    if is_empty_array(value) {
        return None;
    }
    let object = value.as_object();
    if object.is_none() {
        errors.push((path.to_string(), format!("The {path} field must be an array.")));
    }
    object
}

fn validate_prefs(changes: &Map<String, Value>) -> Errors {
    let mut errors = Errors::new();
    check_bools(changes, "", &["toast", "os", "sound"], &mut errors);
    if let Some(dnd) = check_object(changes, "dnd", "dnd", &mut errors) {
        check_bools(dnd, "dnd.", &["manual", "allow_high"], &mut errors);
        if let Some(until) = dnd.get("until")
            && !until.is_null()
            && !until.as_str().is_some_and(is_date)
        {
            errors.push(("dnd.until".into(), "The dnd.until field must be a valid date.".into()));
        }
        if let Some(schedule) = check_object(dnd, "schedule", "dnd.schedule", &mut errors) {
            check_bools(schedule, "dnd.schedule.", &["enabled"], &mut errors);
            for key in ["from", "to"] {
                if let Some(value) = schedule.get(key)
                    && !value.as_str().is_some_and(is_hour_minute)
                {
                    errors.push((format!("dnd.schedule.{key}"), format!("The dnd.schedule.{key} field must match the format H:i.")));
                }
            }
        }
    }
    if let Some(packages) = check_object(changes, "packages", "packages", &mut errors) {
        for slug in packages.keys() {
            let path = format!("packages.{slug}");
            let Some(package) = check_object(packages, slug, &path, &mut errors) else {
                continue;
            };
            check_bools(package, &format!("{path}."), &["enabled", "toast", "os", "sound"], &mut errors);
            if let Some(kinds) = check_object(package, "kinds", &format!("{path}.kinds"), &mut errors) {
                for kind in kinds.keys() {
                    check_bools(kinds, &format!("{path}.kinds."), &[kind.as_str()], &mut errors);
                }
            }
        }
    }
    errors
}

/// Stored preferences merged over the defaults.
pub async fn prefs(pool: &DbPool) -> Value {
    let mut prefs = prefs_defaults();
    if let Some(stored @ Value::Object(_)) = crate::preferences::get_setting_json::<Value>(pool, PREFS_KEY).await {
        merge(&mut prefs, stored);
    }
    prefs
}

/// Records whether a workspace page has focus; a stale report counts as unfocused.
pub async fn presence(body: Bytes) -> Response {
    let data = body_object(&body);
    let Some(focused) = data.get("focused").and_then(Value::as_bool) else {
        return validation_error(vec![bool_error("focused")]);
    };
    os_notify::set_presence(focused);
    Json(json!({ "ok": true })).into_response()
}

pub async fn os_status() -> Response {
    Json(json!(os_notify::notifier().status())).into_response()
}

/// Sends one banner directly, bypassing the stored feed (a call ringtone or a package's own toast).
pub async fn os_send(state: State<AppState>, body: Bytes) -> Response {
    let data = body_object(&body);
    let mut errors = Errors::new();
    let title = string_field(&data, "title", 200, &mut errors);
    if field(&data, "title").is_none() {
        errors.push(("title".into(), "The title field is required.".into()));
    }
    let body_text = string_field(&data, "body", 1000, &mut errors);
    let subtitle = string_field(&data, "subtitle", 200, &mut errors);
    let click_url = string_field(&data, "click_url", 500, &mut errors);
    let tag = string_field(&data, "tag", 191, &mut errors);
    if !errors.is_empty() {
        return validation_error(errors);
    }
    let Some(title) = title else {
        return validation_error(vec![("title".into(), "The title field is required.".into())]);
    };
    let notice = OsNotice {
        title,
        subtitle,
        body: body_text,
        click_url: click_url.filter(|url| url.starts_with("http://") || url.starts_with("https://") || url.starts_with('/')),
        tag,
        sound: data.get("sound").and_then(Value::as_bool).unwrap_or(false),
        is_call: data.get("is_call").and_then(Value::as_bool).unwrap_or(false),
    };
    let notifier = os_notify::notifier();
    if notice.is_call {
        notifier.ring();
    }
    let ok = notifier.send(&notice);
    let _ = &state;
    Json(json!({ "ok": ok })).into_response()
}

pub async fn ringtone_stop() -> Response {
    os_notify::notifier().stop_ringtone();
    Json(json!({ "ok": true })).into_response()
}

pub async fn show_prefs(State(state): State<AppState>) -> Response {
    match state.pool().await {
        Some(pool) => Json(prefs(&pool).await).into_response(),
        None => Json(prefs_defaults()).into_response(),
    }
}

pub async fn update_prefs(State(state): State<AppState>, body: Bytes) -> Response {
    let changes = body_object(&body);
    let errors = validate_prefs(&changes);
    if !errors.is_empty() {
        return validation_error(errors);
    }
    let Some(pool) = state.pool().await else {
        return database_unavailable();
    };
    let defaults = prefs_defaults();
    let mut merged = prefs(&pool).await;
    merge(&mut merged, Value::Object(known(&changes, defaults.as_object().unwrap_or(&Map::new()))));
    if let Err(error) = state.set_setting(&pool, PREFS_KEY, &merged).await {
        return storage_failed(&error);
    }
    Json(merged).into_response()
}

#[cfg(test)]
mod os_delivery_tests {
    use super::*;

    fn at(hour: u32, minute: u32) -> DateTime<Utc> {
        chrono::TimeZone::with_ymd_and_hms(&Utc, 2026, 11, 27, hour, minute, 0).unwrap()
    }

    fn record(kind: &str, source: &str, priority: &str) -> Value {
        json!({ "kind": kind, "source": source, "priority": priority })
    }

    #[test]
    fn a_focused_page_suppresses_every_os_banner() {
        let prefs = prefs_defaults();
        assert!(!os_gate(&record("message", "dchat", "normal"), &prefs, true, at(12, 0)));
        assert!(!wants_sound(&record("message", "dchat", "normal"), &prefs, true, at(12, 0)));
    }

    #[test]
    fn quiet_hours_block_normal_but_let_high_priority_through() {
        let mut prefs = prefs_defaults();
        prefs["dnd"]["manual"] = json!(true);
        assert!(!os_gate(&record("message", "dchat", "normal"), &prefs, false, at(12, 0)));
        assert!(os_gate(&record("call", "dchat", "high"), &prefs, false, at(12, 0)));

        prefs["dnd"]["allow_high"] = json!(false);
        assert!(!os_gate(&record("call", "dchat", "high"), &prefs, false, at(12, 0)));
    }

    #[test]
    fn a_schedule_wraps_midnight() {
        let mut prefs = prefs_defaults();
        prefs["dnd"]["schedule"] = json!({ "enabled": true, "from": "22:00", "to": "07:00" });
        assert!(dnd_active(&prefs, at(23, 30)));
        assert!(dnd_active(&prefs, at(6, 59)));
        assert!(!dnd_active(&prefs, at(12, 0)));
    }

    #[test]
    fn per_package_switches_win_over_the_global_one() {
        let mut prefs = prefs_defaults();
        prefs["packages"] = json!({ "dchat": { "os": false, "sound": false } });
        assert!(!os_gate(&record("message", "dchat", "normal"), &prefs, false, at(12, 0)));
        assert!(!wants_sound(&record("message", "dchat", "normal"), &prefs, false, at(12, 0)));
        assert!(os_gate(&record("message", "dnote", "normal"), &prefs, false, at(12, 0)));
    }

    #[test]
    fn a_silent_presentation_stays_in_the_feed() {
        let prefs = prefs_defaults();
        let mut silent = record("message", "dchat", "normal");
        silent["meta"] = json!({ "present": "silent" });
        assert!(!os_gate(&silent, &prefs, false, at(12, 0)));
        assert!(!wants_sound(&silent, &prefs, false, at(12, 0)));
    }

    #[test]
    fn resolved_text_prefers_the_translation_then_the_raw_text() {
        let i18n = dlabs_i18n::I18n::new();
        let params = json!({});
        assert_eq!(resolved_text(&i18n, "en", None, Some("Raw".into()), &params), "Raw");
        assert_eq!(
            resolved_text(&i18n, "en", Some("missing.key".into()), Some("Raw".into()), &params),
            "Raw"
        );
        assert_eq!(resolved_text(&i18n, "en", Some("missing.key".into()), None, &params), "missing.key");
    }
}
