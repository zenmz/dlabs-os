//! Handlers for kernel preferences API routes.

use crate::message::{ApiMessage, ValidationErrorResponse};
use crate::router::AppState;
use axum::Json;
use axum::extract::{Multipart, Path as AxumPath, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use dlabs_db::DbPool;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Helper to get a raw string setting from SQLite.
pub async fn get_setting_raw(pool: &DbPool, key: &str) -> Option<String> {
    let row = sqlx::query("SELECT value FROM settings WHERE key = ?")
        .bind(key)
        .fetch_optional(pool.inner())
        .await
        .ok()??;
    row.try_get("value").ok()
}

/// Helper to get a JSON-deserialized setting from SQLite.
pub async fn get_setting_json<T: for<'de> Deserialize<'de>>(pool: &DbPool, key: &str) -> Option<T> {
    let raw = get_setting_raw(pool, key).await?;
    serde_json::from_str(&raw).ok()
}

/// Upserts a JSON setting into SQLite; handlers go through `AppState::set_setting` so plugins see it.
pub(crate) async fn set_setting_json<T: Serialize + ?Sized>(
    pool: &DbPool,
    key: &str,
    value: &T,
) -> Result<String, sqlx::Error> {
    let val_str = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
    sqlx::query(
        "INSERT INTO settings (key, value, created_at, updated_at)
         VALUES (?, ?, datetime('now'), datetime('now'))
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(key)
    .bind(&val_str)
    .execute(pool.inner())
    .await?;
    Ok(val_str)
}

// ==========================================
// Dock Order
// ==========================================

pub async fn show_dock_order(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"order": [], "hidden": []}))).into_response();
    };

    let order: Vec<String> = get_setting_json(pool, "dock_order")
        .await
        .unwrap_or_default();
    let hidden: Vec<String> = get_setting_json(pool, "dock_hidden")
        .await
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({ "order": order, "hidden": hidden })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct UpdateDockOrderPayload {
    pub order: Option<Value>,
    pub hidden: Option<Value>,
}

/// Returns the single pinned dock slug (lowest-slug built-in protected plugin declaring
/// `role: "system-settings"`). External packages claiming the flag/role are ignored.
pub fn pinned_system_slugs(state: &AppState) -> Vec<String> {
    let roots = state.package_roots();
    let best = crate::packages::manifest::scan_raw_packages(roots, "plugins")
        .into_iter()
        .filter(|(dir, m)| {
            roots.in_bundle(dir)
                && m.get("headless") != Some(&Value::Bool(true))
                && m.get("protected") == Some(&Value::Bool(true))
                && m.get("role").and_then(Value::as_str) == Some("system-settings")
        })
        .filter_map(|(_, m)| m.get("slug").and_then(Value::as_str).map(ToString::to_string))
        .min();
    best.into_iter().collect()
}

pub async fn update_dock_order(
    State(state): State<AppState>,
    Json(payload): Json<UpdateDockOrderPayload>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();

    // Validate order if present
    let mut order_clean: Option<Vec<String>> = None;
    if let Some(order_val) = payload.order {
        if let Some(arr) = order_val.as_array() {
            let mut list = Vec::new();
            let mut seen = std::collections::HashSet::new();
            let mut has_dup = false;

            for item in arr {
                if let Some(s) = item.as_str() {
                    if !seen.insert(s.to_string()) {
                        has_dup = true;
                    }
                    list.push(s.to_string());
                } else {
                    errors.insert(
                        "order".to_string(),
                        vec!["The order must be strings.".to_string()],
                    );
                    break;
                }
            }
            if has_dup {
                errors.insert(
                    "order".to_string(),
                    vec!["The order field has a duplicate value.".to_string()],
                );
            }
            order_clean = Some(list);
        } else {
            errors.insert(
                "order".to_string(),
                vec!["The order field must be an array.".to_string()],
            );
        }
    }

    // Validate hidden if present
    let pinned = pinned_system_slugs(&state);
    let mut hidden_clean: Option<Vec<String>> = None;
    if let Some(hidden_val) = payload.hidden {
        if let Some(arr) = hidden_val.as_array() {
            let mut list = Vec::new();
            let mut seen = std::collections::HashSet::new();

            for item in arr {
                if let Some(s) = item.as_str() {
                    if pinned.iter().any(|p| p == s) {
                        errors.insert(
                            "hidden".to_string(),
                            vec!["The selected hidden is invalid.".to_string()],
                        );
                        break;
                    }
                    if !seen.insert(s.to_string()) {
                        errors.insert(
                            "hidden".to_string(),
                            vec!["The hidden field has a duplicate value.".to_string()],
                        );
                        break;
                    }
                    list.push(s.to_string());
                } else {
                    errors.insert(
                        "hidden".to_string(),
                        vec!["The hidden must be strings.".to_string()],
                    );
                    break;
                }
            }
            hidden_clean = Some(list);
        } else {
            errors.insert(
                "hidden".to_string(),
                vec!["The hidden field must be an array.".to_string()],
            );
        }
    }

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    if let Some(order) = order_clean {
        let _ = state.set_setting(pool, "dock_order", &order).await;
    }
    if let Some(hidden) = hidden_clean {
        let _ = state.set_setting(pool, "dock_hidden", &hidden).await;
    }

    show_dock_order(State(state)).await
}

// ==========================================
// Desktop Icons
// ==========================================

pub async fn show_desktop_icons(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"items": []}))).into_response();
    };

    let items: Vec<Value> = get_setting_json(pool, "desktop_icons")
        .await
        .unwrap_or_default();
    (StatusCode::OK, Json(json!({ "items": items }))).into_response()
}

pub async fn update_desktop_icons(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let Some(items) = payload.get("items").and_then(|i| i.as_array()) else {
        let mut errors = HashMap::new();
        errors.insert(
            "items".to_string(),
            vec!["The items field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };

    let _ = state.set_setting(pool, "desktop_icons", items).await;
    (StatusCode::OK, Json(json!({ "items": items }))).into_response()
}

// ==========================================
// Sidebar Widths
// ==========================================

pub async fn show_sidebar_widths(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"widths": []}))).into_response();
    };

    let widths: Value = get_setting_json(pool, "sidebar_widths")
        .await
        .unwrap_or_else(|| json!([]));
    (StatusCode::OK, Json(json!({ "widths": widths }))).into_response()
}

pub async fn update_sidebar_widths(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let Some(widths) = payload.get("widths") else {
        let mut errors = HashMap::new();
        errors.insert(
            "widths".to_string(),
            vec!["The widths field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };

    let _ = state.set_setting(pool, "sidebar_widths", widths).await;
    (StatusCode::OK, Json(json!({ "widths": widths }))).into_response()
}

// ==========================================
// Widget Layout
// ==========================================

pub async fn show_widget_layout(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"layout": []}))).into_response();
    };

    let layout: Value = get_setting_json(pool, "widget_layout")
        .await
        .unwrap_or_else(|| json!([]));
    (StatusCode::OK, Json(json!({ "layout": layout }))).into_response()
}

/// Drops every saved `widget_layout` entry of `slug` (`WidgetLayout::remove`); true when something was removed.
pub async fn remove_widget_layout_entries(pool: &DbPool, slug: &str) -> bool {
    let Some(Value::Object(entries)) = get_setting_json::<Value>(pool, "widget_layout").await else {
        return false;
    };

    let prefix = format!("{slug}:");
    let total = entries.len();
    let kept: serde_json::Map<String, Value> =
        entries.into_iter().filter(|(key, _)| !key.starts_with(&prefix)).collect();
    if kept.len() == total {
        return false;
    }

    set_setting_json(pool, "widget_layout", &Value::Object(kept)).await.is_ok()
}

pub async fn update_widget_layout(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    // `present|array`: an empty map is a valid reset, a missing map is not.
    let layout = match payload.get("layout") {
        Some(Value::Object(map)) => Value::Object(map.clone()),
        Some(Value::Array(arr)) if arr.is_empty() => Value::Array(Vec::new()),
        _ => {
            let mut errors = HashMap::new();
            errors.insert(
                "layout".to_string(),
                vec!["The layout field is required.".to_string()],
            );
            return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
        }
    };

    let mut errors = HashMap::new();
    if let Some(entries) = layout.as_object() {
        for (key, entry) in entries {
            match entry {
                Value::Object(fields) => validate_widget_layout_entry(key, fields, &mut errors),
                Value::Array(arr) if arr.is_empty() => {}
                _ => {
                    errors.insert(
                        format!("layout.{key}"),
                        vec!["The layout entry must be an object.".to_string()],
                    );
                }
            }
        }
    }

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    if let Err(e) = state.set_setting(pool, "widget_layout", &layout).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiMessage::new("server.internal_error", format!("Failed to store the widget layout: {e}"))),
        )
            .into_response();
    }
    (StatusCode::OK, Json(json!({ "layout": layout }))).into_response()
}

/// Per-entry rules of `WidgetLayoutController::update`: every field optional, numbers inside the 24x14 grid.
fn validate_widget_layout_entry(key: &str, fields: &serde_json::Map<String, Value>, errors: &mut HashMap<String, Vec<String>>) {
    let bounds = [("col", 0.0, 23.0), ("row", 0.0, 13.0), ("colSpan", 1.0, 24.0), ("rowSpan", 1.0, 14.0)];
    for (field, min, max) in bounds {
        let Some(value) = fields.get(field) else { continue };
        let path = format!("layout.{key}.{field}");
        match widget_layout_number(value) {
            Some(n) if n >= min && n <= max => {}
            _ => {
                errors.insert(path, vec![format!("The {field} field must be an integer between {min} and {max}.")]);
            }
        }
    }

    if let Some(value) = fields.get("hidden")
        && !value.is_boolean()
    {
        errors.insert(
            format!("layout.{key}.hidden"),
            vec!["The hidden field must be true or false.".to_string()],
        );
    }
}

/// JSON numbers and numeric strings are accepted, matching Laravel's `integer` rule on form input.
fn widget_layout_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.fract() == 0.0),
        _ => None,
    }
}

// ==========================================
// Window Layout
// ==========================================

const PRIMARY_DISPLAY: &str = "1";
const DISPLAY_MODE_KEY: &str = "desktop_display_mode";

fn is_valid_display_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s.chars().all(|c| c.is_ascii_digit())
}

fn is_valid_tab_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn validate_optional_display(
    payload: &Value,
    field: &str,
    errors: &mut HashMap<String, Vec<String>>,
) -> Option<String> {
    match payload.get(field) {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if is_valid_display_id(s) => Some(s.clone()),
        Some(_) => {
            errors.insert(
                field.to_string(),
                vec![format!("The {field} format is invalid.")],
            );
            None
        }
    }
}

fn merge_display(current: &Value, display: &str, mut incoming: Value) -> Value {
    let existing_windows = current
        .get("windows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut merged: Vec<Value> = existing_windows
        .into_iter()
        .filter(|w| {
            w.as_object()
                .map(|obj| {
                    obj.get("display")
                        .and_then(Value::as_str)
                        .unwrap_or(PRIMARY_DISPLAY)
                        != display
                })
                .unwrap_or(false)
        })
        .collect();

    if let Some(incoming_windows) = incoming.get_mut("windows").and_then(Value::as_array_mut) {
        for win in incoming_windows.drain(..) {
            if let Value::Object(mut obj) = win {
                if !obj.get("display").is_some_and(Value::is_string) {
                    obj.insert("display".to_string(), Value::String(display.to_string()));
                }
                merged.push(Value::Object(obj));
            }
        }
    }

    let mut spaces = current
        .get("activeSpaces")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let has_active_spaces = current
        .as_object()
        .is_some_and(|o| o.contains_key("activeSpaces"));
    if !has_active_spaces
        && let Some(active) = current.get("activeSpace").filter(|v| !v.is_null())
    {
        spaces.insert(PRIMARY_DISPLAY.to_string(), active.clone());
    }
    let incoming_active = incoming.get("activeSpace").cloned().unwrap_or(Value::Null);
    spaces.insert(display.to_string(), incoming_active);

    let primary_space = spaces
        .get(PRIMARY_DISPLAY)
        .cloned()
        .unwrap_or(Value::Null);
    let viewport = incoming
        .get("viewport")
        .filter(|v| !v.is_null())
        .cloned()
        .or_else(|| current.get("viewport").cloned())
        .unwrap_or(Value::Null);

    json!({
        "windows": merged,
        "activeSpace": primary_space,
        "activeSpaces": Value::Object(spaces),
        "viewport": viewport,
    })
}

async fn current_display_mode(state: &AppState) -> String {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return "mirror".to_string();
    };
    get_setting_raw(pool, DISPLAY_MODE_KEY)
        .await
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| matches!(s.as_str(), "mirror" | "extend"))
        .unwrap_or_else(|| "mirror".to_string())
}

pub async fn show_window_layout(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"windows": []}))).into_response();
    };

    let layout: Value = get_setting_json(pool, "window_layout")
        .await
        .unwrap_or_else(|| json!({"windows": []}));
    (StatusCode::OK, Json(layout)).into_response()
}

/// Drops every window belonging to `slug` from `window_layout` and broadcasts the change; returns
/// `true` when at least one window was removed (upstream `WindowLayout::remove`).
pub async fn remove_window_layout_entries(state: &AppState, pool: &DbPool, slug: &str) -> bool {
    let Some(mut layout) = get_setting_json::<Value>(pool, "window_layout").await else {
        return false;
    };
    let Some(windows) = layout.get("windows").and_then(Value::as_array) else {
        return false;
    };

    let total = windows.len();
    let kept: Vec<Value> = windows
        .iter()
        .filter(|w| w.get("pluginSlug").and_then(Value::as_str) != Some(slug))
        .cloned()
        .collect();
    if kept.len() == total {
        return false;
    }

    if let Some(obj) = layout.as_object_mut() {
        obj.insert("windows".to_string(), Value::Array(kept));
    }
    if state.set_setting(pool, "window_layout", &layout).await.is_err() {
        return false;
    }

    state
        .broadcast("window-layout", "window-layout.updated", &layout)
        .await;
    true
}

pub async fn update_window_layout(
    State(state): State<AppState>,
    Json(mut payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors = HashMap::new();
    if !payload.get("windows").is_some_and(Value::is_array) {
        errors.insert(
            "windows".to_string(),
            vec!["The windows field is required.".to_string()],
        );
    }
    let display = validate_optional_display(&payload, "display", &mut errors);
    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let origin_id = payload
        .as_object_mut()
        .and_then(|obj| obj.remove("originId"));
    if let Some(obj) = payload.as_object_mut() {
        obj.remove("display");
    }

    let stored = if let Some(display_id) = display.as_deref() {
        let current = get_setting_json(pool, "window_layout")
            .await
            .unwrap_or_else(|| json!({}));
        merge_display(&current, display_id, payload)
    } else {
        payload
    };

    let _ = state.set_setting(pool, "window_layout", &stored).await;

    let mut broadcast_data = stored.clone();
    if let (Some(obj), Some(oid)) = (broadcast_data.as_object_mut(), origin_id) {
        obj.insert("originId".to_string(), oid);
    }
    state
        .broadcast("window-layout", "window-layout.updated", &broadcast_data)
        .await;

    (StatusCode::OK, Json(stored)).into_response()
}

// ==========================================
// Desktop Preferences: Background, Theme, Skin, Locale
// ==========================================

const WALLPAPER_DIR: &str = "wallpapers";
const WALLPAPER_MAX_BYTES: usize = 20_480 * 1024;
const GLASS_KEY: &str = "desktop_glass";

fn wallpaper_extension(filename: Option<&str>, content_type: Option<&str>) -> Option<&'static str> {
    let ext = filename
        .and_then(|name| std::path::Path::new(name).extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("jpg" | "jpeg") => return Some("jpg"),
        Some("png") => return Some("png"),
        Some("webp") => return Some("webp"),
        Some("gif") => return Some("gif"),
        _ => {}
    }
    match content_type.map(|ct| ct.split(';').next().unwrap_or("").trim()) {
        Some("image/jpeg") => Some("jpg"),
        Some("image/png") => Some("png"),
        Some("image/webp") => Some("webp"),
        Some("image/gif") => Some("gif"),
        _ => None,
    }
}

fn is_valid_wallpaper_name(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && matches!(ext, "jpg" | "jpeg" | "png" | "webp" | "gif")
}

fn wallpaper_mime(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        _ => "application/octet-stream",
    }
}

pub async fn show_background(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::OK,
            Json(json!({ "background": null, "max_upload_bytes": WALLPAPER_MAX_BYTES })),
        )
            .into_response();
    };

    let bg: Value = get_setting_json(pool, "desktop_background")
        .await
        .unwrap_or(Value::Null);
    (
        StatusCode::OK,
        Json(json!({ "background": bg, "max_upload_bytes": WALLPAPER_MAX_BYTES })),
    )
        .into_response()
}

pub async fn update_background(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let reset = payload
        .get("reset")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let bg_value = if reset {
        Value::Null
    } else {
        let Some(full) = payload.get("full").and_then(Value::as_str) else {
            let mut errors = HashMap::new();
            errors.insert(
                "full".to_string(),
                vec!["The full field is required when reset is not present.".to_string()],
            );
            return ValidationErrorResponse::new("The given data was invalid.", errors)
                .into_response();
        };

        json!({
            "full": full,
            "photographer": payload.get("photographer").and_then(Value::as_str),
            "photographer_url": payload.get("photographer_url").and_then(Value::as_str),
            "download_location": payload.get("download_location").and_then(Value::as_str),
        })
    };

    let _ = state.set_setting(pool, "desktop_background", &bg_value).await;
    (StatusCode::OK, Json(json!({ "background": bg_value }))).into_response()
}

pub async fn upload_background(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut image_bytes: Option<Vec<u8>> = None;
    let mut image_ext: Option<&'static str> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        if field.name() != Some("image") {
            continue;
        }
        let filename = field.file_name().map(str::to_string);
        let content_type = field.content_type().map(str::to_string);
        let Ok(bytes) = field.bytes().await else {
            let mut errors = HashMap::new();
            errors.insert(
                "image".to_string(),
                vec!["The image failed to upload.".to_string()],
            );
            return ValidationErrorResponse::new("The given data was invalid.", errors)
                .into_response();
        };
        if bytes.len() > WALLPAPER_MAX_BYTES {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({
                    "message": format!("Image exceeds the {} byte upload limit.", WALLPAPER_MAX_BYTES),
                })),
            )
                .into_response();
        }
        image_ext = wallpaper_extension(filename.as_deref(), content_type.as_deref());
        image_bytes = Some(bytes.to_vec());
        break;
    }

    let (Some(bytes), Some(ext)) = (image_bytes, image_ext) else {
        let mut errors = HashMap::new();
        errors.insert(
            "image".to_string(),
            vec!["The image must be a file of type: jpg, jpeg, png, webp, gif.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };
    if bytes.is_empty() {
        let mut errors = HashMap::new();
        errors.insert(
            "image".to_string(),
            vec!["The image field must not be empty.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let dir = state.config.data_dir.join(WALLPAPER_DIR);
    if tokio::fs::create_dir_all(&dir).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }

    let name = format!("{}.{ext}", uuid::Uuid::new_v4());
    if tokio::fs::write(dir.join(&name), &bytes).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let photo = json!({
        "full": format!("/api/desktop-preferences/background/file/{name}"),
        "photographer": Value::Null,
        "photographer_url": Value::Null,
        "download_location": Value::Null,
    });
    let _ = state.set_setting(pool, "desktop_background", &photo).await;
    (StatusCode::OK, Json(json!({ "background": photo }))).into_response()
}

pub async fn background_file(
    State(state): State<AppState>,
    AxumPath(name): AxumPath<String>,
) -> Response {
    if !is_valid_wallpaper_name(&name) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = state.config.data_dir.join(WALLPAPER_DIR).join(&name);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, wallpaper_mime(&name)),
            (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
        ],
        bytes,
    )
        .into_response()
}

pub async fn show_glass(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({ "glass": null }))).into_response();
    };
    let glass: Value = get_setting_json(pool, GLASS_KEY)
        .await
        .unwrap_or(Value::Null);
    (StatusCode::OK, Json(json!({ "glass": glass }))).into_response()
}

pub async fn update_glass(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let reset = payload
        .get("reset")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let glass_value = if reset {
        Value::Null
    } else {
        let mut errors = HashMap::new();
        let opacity = payload.get("opacity").and_then(Value::as_f64);
        let blur = payload.get("blur").and_then(Value::as_f64);
        match opacity {
            Some(v) if (0.0..=1.0).contains(&v) => {}
            _ => {
                errors.insert(
                    "opacity".to_string(),
                    vec!["The opacity must be between 0 and 1.".to_string()],
                );
            }
        }
        match blur {
            Some(v) if (0.0..=24.0).contains(&v) => {}
            _ => {
                errors.insert(
                    "blur".to_string(),
                    vec!["The blur must be between 0 and 24.".to_string()],
                );
            }
        }
        if !errors.is_empty() {
            return ValidationErrorResponse::new("The given data was invalid.", errors)
                .into_response();
        }
        let op = ((opacity.unwrap_or(0.0) * 100.0).round()) / 100.0;
        let bl = ((blur.unwrap_or(0.0) * 10.0).round()) / 10.0;
        json!({
            "opacity": op,
            "blur": bl,
        })
    };

    let _ = state.set_setting(pool, GLASS_KEY, &glass_value).await;
    (StatusCode::OK, Json(json!({ "glass": glass_value }))).into_response()
}

pub async fn show_theme(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"theme": "auto"}))).into_response();
    };

    let theme: String = get_setting_raw(pool, "desktop_theme")
        .await
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());
    (StatusCode::OK, Json(json!({ "theme": theme }))).into_response()
}

pub async fn update_theme(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let theme = payload
        .get("theme")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !matches!(theme, "light" | "dark" | "auto") {
        let mut errors = HashMap::new();
        errors.insert(
            "theme".to_string(),
            vec!["The selected theme is invalid.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let _ = state.set_setting(pool, "desktop_theme", &theme).await;
    (StatusCode::OK, Json(json!({ "theme": theme }))).into_response()
}

pub async fn show_skin(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"skin": "default"}))).into_response();
    };

    let skin: String = get_setting_raw(pool, "desktop_skin")
        .await
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_string());
    (StatusCode::OK, Json(json!({ "skin": skin }))).into_response()
}

pub async fn update_skin(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let skin = payload
        .get("skin")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let is_valid_slug = !skin.is_empty()
        && skin.len() <= 64
        && skin
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');

    if !is_valid_slug {
        let mut errors = HashMap::new();
        errors.insert(
            "skin".to_string(),
            vec!["The skin format is invalid.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    if skin != "default" {
        let theme_dir = state.workspace_root.join("resources/themes").join(skin);
        if !theme_dir.is_dir() {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": format!("Theme '{skin}' is not installed.") })),
            )
                .into_response();
        }
    }

    let _ = state.set_setting(pool, "desktop_skin", &skin).await;
    (StatusCode::OK, Json(json!({ "skin": skin }))).into_response()
}

pub async fn show_display_mode(State(state): State<AppState>) -> Response {
    let mode = current_display_mode(&state).await;
    (StatusCode::OK, Json(json!({ "mode": mode }))).into_response()
}

pub async fn update_display_mode(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mode = payload
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !matches!(mode, "mirror" | "extend") {
        let mut errors = HashMap::new();
        errors.insert(
            "mode".to_string(),
            vec!["The selected mode is invalid.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let _ = state.set_setting(pool, DISPLAY_MODE_KEY, &mode).await;
    (StatusCode::OK, Json(json!({ "mode": mode }))).into_response()
}

pub async fn heartbeat_display(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let mut errors = HashMap::new();
    let tab_id = match payload.get("tabId").and_then(Value::as_str) {
        Some(s) if is_valid_tab_id(s) => s,
        _ => {
            errors.insert(
                "tabId".to_string(),
                vec!["The tabId field is invalid.".to_string()],
            );
            ""
        }
    };
    let held = validate_optional_display(&payload, "display", &mut errors);
    let preferred = validate_optional_display(&payload, "preferred", &mut errors);
    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let mode = current_display_mode(&state).await;
    if mode != "extend" {
        state.display_registry.release(tab_id);
        return (StatusCode::OK, Json(json!({ "mode": mode, "display": null }))).into_response();
    }

    let display = state
        .display_registry
        .heartbeat(tab_id, held.as_deref(), preferred.as_deref());
    (
        StatusCode::OK,
        Json(json!({
            "mode": mode,
            "display": display,
            "ttl": crate::display_registry::TTL_SECONDS,
        })),
    )
        .into_response()
}

pub async fn release_display(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(tab_id) = payload
        .get("tabId")
        .and_then(Value::as_str)
        .filter(|s| is_valid_tab_id(s))
    else {
        let mut errors = HashMap::new();
        errors.insert(
            "tabId".to_string(),
            vec!["The tabId field is invalid.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };

    state.display_registry.release(tab_id);
    StatusCode::NO_CONTENT.into_response()
}

pub async fn show_locale(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"locale": "en"}))).into_response();
    };

    let locale: String = get_setting_raw(pool, "locale")
        .await
        .map(|s| s.trim_matches('"').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "en".to_string());
    (StatusCode::OK, Json(json!({ "locale": locale }))).into_response()
}

pub async fn update_locale(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let locale = payload
        .get("locale")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !matches!(locale, "en" | "id") {
        let translated = state
            .i18n
            .translate_params("desktop.locale_unsupported", [("locale", locale)], "en")
            .unwrap_or_else(|_| format!("Locale \"{locale}\" is not supported yet."));

        let msg = ApiMessage {
            message: translated,
            key: "desktop.locale_unsupported".to_string(),
            params: json!({ "locale": locale }),
        };
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(msg)).into_response();
    }

    let _ = state.set_setting(pool, "locale", &locale).await;
    (StatusCode::OK, Json(json!({ "locale": locale }))).into_response()
}

// ==========================================
// Themes (Skins)
// ==========================================

pub async fn list_themes(State(state): State<AppState>) -> Response {
    let themes_dir = state.workspace_root.join("resources/themes");
    let mut themes = Vec::new();

    if let Ok(entries) = std::fs::read_dir(themes_dir) {
        for entry in entries.flatten() {
            let manifest_path = entry.path().join("manifest.json");
            if manifest_path.is_file()
                && let Ok(content) = std::fs::read_to_string(&manifest_path)
                && let Ok(data) = serde_json::from_str::<Value>(&content)
            {
                let slug = data
                    .get("slug")
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| entry.file_name().to_string_lossy().to_string());

                themes.push(json!({
                    "slug": slug,
                    "name": data.get("name").and_then(Value::as_str).unwrap_or(&slug),
                    "description": data.get("description").and_then(Value::as_str).unwrap_or(""),
                    "swatch": data.get("swatch").and_then(Value::as_array).cloned().unwrap_or_default(),
                }));
            }
        }
    }

    (StatusCode::OK, Json(json!({ "themes": themes }))).into_response()
}

pub async fn get_theme_css(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    if !slug
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return StatusCode::NOT_FOUND.into_response();
    }

    let css_path = state
        .workspace_root
        .join("resources/themes")
        .join(&slug)
        .join("theme.css");
    if !css_path.is_file() {
        return StatusCode::NOT_FOUND.into_response();
    }

    let Ok(content) = tokio::fs::read(&css_path).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/css; charset=utf-8")],
        content,
    )
        .into_response()
}

// ==========================================
// Onboarding
// ==========================================

pub async fn complete_onboarding(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    if let Some(display_name) = payload.get("displayName").and_then(Value::as_str)
        && !display_name.is_empty()
    {
        let _ = state.set_setting(pool, "user_display_name", &display_name).await;
    }

    if let Some(workspace_name) = payload.get("workspaceName").and_then(Value::as_str)
        && !workspace_name.is_empty()
    {
        let _ = state.set_setting(pool, "workspace_name", &workspace_name).await;
    }

    if let Some(pin) = payload.get("pin").and_then(Value::as_str)
        && !pin.is_empty()
        && let Ok(hashed) = dlabs_crypt::hash_pin(pin, None)
    {
        let pin_obj = json!({
            "hash": hashed,
            "length": pin.len(),
        });
        let _ = state.set_setting(pool, "lock_pin", &pin_obj).await;
    }

    let _ = state.set_setting(pool, "onboarding_completed", &true).await;
    (StatusCode::OK, Json(json!({ "onboarded": true }))).into_response()
}

pub async fn mark_tour_seen(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let _ = state.set_setting(pool, "feature_tour_seen", &true).await;
    (StatusCode::OK, Json(json!({ "featureTourSeen": true }))).into_response()
}

// ==========================================
// Unsplash Proxy
// ==========================================

pub async fn search_unsplash(Query(params): Query<HashMap<String, String>>) -> Response {
    let key = std::env::var("UNSPLASH_ACCESS_KEY").unwrap_or_default();
    if key.trim().is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "message": "UNSPLASH_ACCESS_KEY is not set in .env" })),
        )
            .into_response();
    }

    let q = params.get("q").map(String::as_str).unwrap_or("").trim();
    if q.is_empty() {
        let mut errors = HashMap::new();
        errors.insert(
            "q".to_string(),
            vec!["The q field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }
    if q.len() > 100 {
        let mut errors = HashMap::new();
        errors.insert(
            "q".to_string(),
            vec!["The q field must not be greater than 100 characters.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let page: u32 = if let Some(p_str) = params.get("page") {
        match p_str.parse::<u32>() {
            Ok(p) if (1..=50).contains(&p) => p,
            _ => {
                let mut errors = HashMap::new();
                errors.insert(
                    "page".to_string(),
                    vec!["The page field must be between 1 and 50.".to_string()],
                );
                return ValidationErrorResponse::new("The given data was invalid.", errors)
                    .into_response();
            }
        }
    } else {
        1
    };

    let client = reqwest::Client::new();
    let resp = client
        .get("https://api.unsplash.com/search/photos")
        .header("Authorization", format!("Client-ID {key}"))
        .header("Accept-Version", "v1")
        .query(&[
            ("query", q),
            ("page", &page.to_string()),
            ("per_page", "18"),
            ("orientation", "landscape"),
        ])
        .send()
        .await;

    let Ok(response) = resp else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "Failed to fetch results from Unsplash" })),
        )
            .into_response();
    };

    if !response.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "Failed to fetch results from Unsplash" })),
        )
            .into_response();
    }

    let Ok(json_body) = response.json::<Value>().await else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "Failed to fetch results from Unsplash" })),
        )
            .into_response();
    };

    let results = json_body
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|photo| {
                    let id = photo.get("id").and_then(Value::as_str).unwrap_or("");
                    let desc = photo
                        .get("description")
                        .and_then(Value::as_str)
                        .or_else(|| photo.get("alt_description").and_then(Value::as_str));
                    let thumb = photo
                        .get("urls")
                        .and_then(|u| u.get("small"))
                        .and_then(Value::as_str);
                    let full = photo
                        .get("urls")
                        .and_then(|u| u.get("full").or_else(|| u.get("regular")))
                        .and_then(Value::as_str);
                    let color = photo
                        .get("color")
                        .and_then(Value::as_str)
                        .unwrap_or("#e2e8f0");
                    let photographer = photo
                        .get("user")
                        .and_then(|u| u.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("Unknown");
                    let photographer_url = photo
                        .get("user")
                        .and_then(|u| u.get("links"))
                        .and_then(|l| l.get("html"))
                        .and_then(Value::as_str)
                        .map(|u| format!("{u}?utm_source=server-test-desktop&utm_medium=referral"));
                    let download_location = photo
                        .get("links")
                        .and_then(|l| l.get("download_location"))
                        .and_then(Value::as_str);

                    json!({
                        "id": id,
                        "description": desc,
                        "thumb": thumb,
                        "full": full,
                        "color": color,
                        "photographer": photographer,
                        "photographer_url": photographer_url,
                        "download_location": download_location,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    (StatusCode::OK, Json(json!({ "results": results }))).into_response()
}

pub async fn track_unsplash_download(Json(payload): Json<Value>) -> Response {
    let key = std::env::var("UNSPLASH_ACCESS_KEY").unwrap_or_default();
    if key.trim().is_empty() {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "message": "UNSPLASH_ACCESS_KEY is not set in .env" })),
        )
            .into_response();
    }

    let Some(download_loc) = payload.get("download_location").and_then(Value::as_str) else {
        let mut errors = HashMap::new();
        errors.insert(
            "download_location".to_string(),
            vec!["The download location field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };

    if !download_loc.starts_with("https://api.unsplash.com/photos/") {
        let mut errors = HashMap::new();
        errors.insert("download_location".to_string(), vec!["The download location field must start with one of the following: https://api.unsplash.com/photos/.".to_string()]);
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let client = reqwest::Client::new();
    let _ = client
        .get(download_loc)
        .header("Authorization", format!("Client-ID {key}"))
        .header("Accept-Version", "v1")
        .send()
        .await;

    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}

fn today_utc_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

// ==========================================
// Greeting Quip
// ==========================================

pub async fn get_greeting_quip(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({"quip": null}))).into_response();
    };

    let cached: Option<Value> = get_setting_json(pool, "greeting_daily_quip").await;
    let today = today_utc_ymd();

    if let Some(val) = cached
        && val.get("date").and_then(Value::as_str) == Some(&today)
        && let Some(text) = val.get("text").and_then(Value::as_str)
    {
        return (StatusCode::OK, Json(json!({ "quip": text }))).into_response();
    }

    (StatusCode::OK, Json(json!({ "quip": null }))).into_response()
}

/// Asks the one-shot AI for today's Arek-Javanese quip; only a successful one is cached, so a failure retries next time.
pub async fn refresh_greeting_quip(State(state): State<AppState>) -> Response {
    let name = match state.pool().await {
        Some(pool) => get_setting_json::<Value>(&pool, "user_display_name").await,
        None => None,
    };
    let name = name.as_ref().and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Bos").to_string();
    let Some(text) = state.ai_one_shot_service().prompt(&greeting_prompt(&name, chrono::Utc::now().date_naive()), None).await
    else {
        return (StatusCode::OK, Json(json!({ "quip": null }))).into_response();
    };
    if let Some(pool) = state.pool().await
        && let Err(error) = state.set_setting(&pool, "greeting_daily_quip", &json!({ "date": today_utc_ymd(), "text": text })).await
    {
        tracing::warn!(%error, "Could not cache the greeting quip");
    }
    (StatusCode::OK, Json(json!({ "quip": text }))).into_response()
}

/// `dddd, D MMMM YYYY` in Indonesian, as Carbon's `id` locale renders it.
fn indonesian_long_date(day: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    const DAYS: [&str; 7] = ["Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu", "Minggu"];
    const MONTHS: [&str; 12] =
        ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];
    let weekday = DAYS[day.weekday().num_days_from_monday() as usize];
    format!("{weekday}, {} {} {}", day.day(), MONTHS[day.month0() as usize], day.year())
}

fn greeting_prompt(name: &str, day: chrono::NaiveDate) -> String {
    format!(
        "Gawéa SIJI pantun/parikan utawa guyonan receh cendhak (1-2 larik) kanggo nyemangati {name} dina iki ({}). \
         PENTING banget soal basa: nganggo dialek AREK Jawa Timur-an (Suroboyo/Malang) sing kenthel lan cair, DUDU basa Jawa halus Solo/Jogja. \
         Nganggoa tembung/partikel khas arek koyo: rek, cak, arek, gak/gak usah, ojok, koen/kon, ambek, lapo, ndang, kate, gari, matoh, sip, sakjane, ta, seh. \
         AJA nganggo tembung halus/kraton koyo: ing, kang, ojo, sampun, badhe, monggo, dalem. \
         Nada-ne srawung/akrab lan lucu, TAPI ojok kasar lan ojok ono pisuhan (gak oleh: jancok, cok, asu, lsp). \
         Kudu original, ora garing, ora klise. \
         Wangsulan MUNG isi pantun/guyonan-e tok — tanpa tembung pambuka, tanpa tanda petik, tanpa emoji.",
        indonesian_long_date(day)
    )
}

// ==========================================
// Metrics, Battery & AI Usage Info
// ==========================================

static BATTERY_SERVICE: OnceLock<dlabs_metrics::battery::BatteryService> = OnceLock::new();
static AI_USAGE_AGGREGATOR: OnceLock<dlabs_metrics::ai_usage::UsageAggregator> = OnceLock::new();

#[derive(Debug, Deserialize)]
pub struct RefreshQuery {
    pub refresh: Option<String>,
}

impl RefreshQuery {
    fn is_refresh(&self) -> bool {
        matches!(
            self.refresh.as_deref().map(str::trim),
            Some("1" | "true" | "TRUE" | "yes" | "on")
        )
    }
}

pub async fn get_metrics_info(State(state): State<AppState>) -> Response {
    let base = std::env::var("METRICS_DAEMON_BASE_PUBLIC")
        .unwrap_or_else(|_| format!("http://127.0.0.1:{}", state.config.ports.metrics));
    (
        StatusCode::OK,
        Json(json!({ "daemon_base": base.trim_end_matches('/') })),
    )
        .into_response()
}

pub async fn get_battery_info(Query(query): Query<RefreshQuery>) -> Response {
    let service = BATTERY_SERVICE.get_or_init(Default::default);
    let snapshot = service.snapshot(query.is_refresh()).await;
    (StatusCode::OK, Json(snapshot)).into_response()
}

pub async fn get_ai_usage_info(
    State(state): State<AppState>,
    Query(query): Query<RefreshQuery>,
) -> Response {
    let selected = match state.pool().await {
        Some(pool) => get_setting_json::<Vec<String>>(&pool, "pkg:ai-usage:providers").await,
        None => None,
    };
    let aggregator = AI_USAGE_AGGREGATOR.get_or_init(Default::default);
    let snapshot = aggregator
        .snapshot(selected.as_deref(), query.is_refresh())
        .await;
    (StatusCode::OK, Json(snapshot)).into_response()
}
