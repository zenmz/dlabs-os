//! Handlers for kernel lock (PIN) API routes.

use crate::message::ValidationErrorResponse;
use crate::preferences::{get_setting_json, set_setting_json};
use crate::router::AppState;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Rate limiter for verify attempts (8 requests per 60 seconds).
#[derive(Debug, Default)]
pub struct LockRateLimiter {
    attempts: Mutex<Vec<Instant>>,
}

impl LockRateLimiter {
    pub fn new() -> Self {
        Self {
            attempts: Mutex::new(Vec::new()),
        }
    }

    pub async fn check_and_record(&self) -> bool {
        let mut list = self.attempts.lock().await;
        let now = Instant::now();
        list.retain(|&t| now.duration_since(t) < Duration::from_secs(60));
        if list.len() >= 8 {
            return false;
        }
        list.push(now);
        true
    }
}

pub async fn get_status(State(state): State<AppState>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::OK,
            Json(json!({
                "enabled": false,
                "idleMinutes": 0,
                "length": null,
            })),
        )
            .into_response();
    };

    let pin_stored: Option<Value> = get_setting_json(pool, "lock_pin").await;
    let idle_stored: Option<Value> = get_setting_json(pool, "lock_idle_minutes").await;

    let enabled = pin_stored.is_some();
    let idle_minutes = idle_stored.and_then(|v| v.as_i64()).unwrap_or(0);
    let length = if enabled {
        pin_stored
            .and_then(|v| v.get("length").and_then(Value::as_i64))
            .or(Some(6))
    } else {
        None
    };

    (
        StatusCode::OK,
        Json(json!({
            "enabled": enabled,
            "idleMinutes": idle_minutes,
            "length": length,
        })),
    )
        .into_response()
}

pub async fn set_pin(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();

    let pin_str = payload.get("pin").and_then(Value::as_str);
    let pin = match pin_str {
        Some(p) if (4..=6).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit()) => p,
        Some(_) => {
            errors.insert(
                "pin".to_string(),
                vec!["The pin field format is invalid.".to_string()],
            );
            return ValidationErrorResponse::new("The pin field format is invalid.", errors)
                .into_response();
        }
        None => {
            errors.insert(
                "pin".to_string(),
                vec!["The pin field is required.".to_string()],
            );
            return ValidationErrorResponse::new("The pin field is required.", errors)
                .into_response();
        }
    };

    let current_stored: Option<Value> = get_setting_json(pool, "lock_pin").await;
    if let Some(stored_obj) = current_stored {
        let stored_hash = stored_obj.get("hash").and_then(Value::as_str).unwrap_or("");
        let current_input = payload.get("current").and_then(Value::as_str).unwrap_or("");
        if !dlabs_crypt::verify_pin(current_input, stored_hash).unwrap_or(false) {
            errors.insert(
                "current".to_string(),
                vec!["Current PIN is incorrect.".to_string()],
            );
            return ValidationErrorResponse::new("Current PIN is incorrect.", errors)
                .into_response();
        }
    }

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let Ok(hashed) = dlabs_crypt::hash_pin(pin, None) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let pin_val = json!({
        "hash": hashed,
        "length": pin.len(),
    });

    if set_setting_json(pool, "lock_pin", &pin_val).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    (StatusCode::OK, Json(json!({ "enabled": true }))).into_response()
}

static RATE_LIMITER: std::sync::OnceLock<LockRateLimiter> = std::sync::OnceLock::new();

fn get_rate_limiter() -> &'static LockRateLimiter {
    RATE_LIMITER.get_or_init(LockRateLimiter::new)
}

pub async fn verify_pin(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    if !get_rate_limiter().check_and_record().await {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(axum::http::header::RETRY_AFTER, "60")],
            Json(json!({ "message": "Too Many Attempts." })),
        )
            .into_response();
    }

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let Some(pin) = payload.get("pin").and_then(Value::as_str) else {
        errors.insert(
            "pin".to_string(),
            vec!["The pin field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    };

    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (StatusCode::OK, Json(json!({ "ok": false }))).into_response();
    };

    let stored: Option<Value> = get_setting_json(pool, "lock_pin").await;
    let ok = if let Some(stored_val) = stored {
        let hash = stored_val.get("hash").and_then(Value::as_str).unwrap_or("");
        dlabs_crypt::verify_pin(pin, hash).unwrap_or(false)
    } else {
        false
    };

    (StatusCode::OK, Json(json!({ "ok": ok }))).into_response()
}

pub async fn disable_pin(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let Some(current) = payload.get("current").and_then(Value::as_str) else {
        errors.insert(
            "current".to_string(),
            vec!["The current field is required.".to_string()],
        );
        return ValidationErrorResponse::new("The current field is required.", errors)
            .into_response();
    };

    let stored: Option<Value> = get_setting_json(pool, "lock_pin").await;
    let is_valid = if let Some(stored_val) = stored {
        let hash = stored_val.get("hash").and_then(Value::as_str).unwrap_or("");
        dlabs_crypt::verify_pin(current, hash).unwrap_or(false)
    } else {
        false
    };

    if !is_valid {
        errors.insert(
            "current".to_string(),
            vec!["Current PIN is incorrect.".to_string()],
        );
        return ValidationErrorResponse::new("Current PIN is incorrect.", errors).into_response();
    }

    if sqlx::query("DELETE FROM settings WHERE key = 'lock_pin'")
        .execute(pool.inner())
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    (StatusCode::OK, Json(json!({ "enabled": false }))).into_response()
}

pub async fn update_idle(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let minutes = match payload.get("idleMinutes") {
        Some(val) if val.is_i64() => {
            let m = val.as_i64().unwrap_or(0);
            if (0..=120).contains(&m) {
                m
            } else {
                errors.insert(
                    "idleMinutes".to_string(),
                    vec!["The idle minutes field must be between 0 and 120.".to_string()],
                );
                0
            }
        }
        Some(_) => {
            errors.insert(
                "idleMinutes".to_string(),
                vec!["The idle minutes field must be an integer.".to_string()],
            );
            0
        }
        None => {
            errors.insert(
                "idleMinutes".to_string(),
                vec!["The idle minutes field is required.".to_string()],
            );
            0
        }
    };

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let clamped = minutes.max(0);
    if set_setting_json(pool, "lock_idle_minutes", &clamped)
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    (StatusCode::OK, Json(json!({ "idleMinutes": minutes }))).into_response()
}

pub async fn update_presence(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let st = match payload.get("state").and_then(Value::as_str) {
        Some(s) if matches!(s, "locked" | "unlocked") => s,
        Some(_) => {
            errors.insert(
                "state".to_string(),
                vec!["The selected state is invalid.".to_string()],
            );
            ""
        }
        None => {
            errors.insert(
                "state".to_string(),
                vec!["The state field is required.".to_string()],
            );
            ""
        }
    };

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let presence_val = json!({
        "state": st,
        "at": now_ts,
    });

    if set_setting_json(pool, "desktop_presence", &presence_val)
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    (StatusCode::OK, Json(json!({ "ok": true }))).into_response()
}
