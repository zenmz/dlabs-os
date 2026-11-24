//! Cross-module helpers: time, encoding (hex/base64), atomic files, CORS, identity.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use axum::{http::StatusCode, response::IntoResponse, Json};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use iroh::SecretKey;
use iroh_gossip::proto::TopicId;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tower_http::cors::CorsLayer;
use tracing::info;

pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Millisecond timestamp, strictly increasing per process so outgoing events stay unique.
pub(crate) fn next_ts() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_TS: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    loop {
        let last = LAST_TS.load(Ordering::Relaxed);
        let ts = if now > last { now } else { last + 1 };
        if LAST_TS
            .compare_exchange_weak(last, ts, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return ts;
        }
    }
}

pub(crate) fn emit(events: &broadcast::Sender<String>, v: Value) {
    let _ = events.send(v.to_string());
}

pub(crate) fn bad_request(msg: &str) -> axum::response::Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response()
}

pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

pub(crate) fn decode_hex32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

pub(crate) fn b64_encode(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

pub(crate) fn b64_decode(s: &str) -> Option<Vec<u8>> {
    B64.decode(s).ok()
}

pub(crate) fn parse_topic(hex: &str) -> Option<TopicId> {
    Some(TopicId::from_bytes(decode_hex32(hex)?))
}

pub(crate) fn load_or_create_identity(path: &Path) -> Result<SecretKey> {
    if path.exists() {
        let bytes = std::fs::read(path).with_context(|| format!("read identity {path:?}"))?;
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .context("identity must be 32 bytes")?;
        set_permissions_0600(path);
        return Ok(SecretKey::from_bytes(&arr));
    }
    let key = SecretKey::generate();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    atomic_write(path, &key.to_bytes()).with_context(|| format!("write identity {path:?}"))?;
    set_permissions_0600(path);
    info!(path = ?path, "new identity created");
    Ok(key)
}

#[cfg(unix)]
pub(crate) fn set_permissions_0600(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
pub(crate) fn set_permissions_0600(_p: &Path) {}

/// Verifies an ed25519 signature (iroh transport identity) over `msg`.
pub(crate) fn verify_ed25519(signer_hex: &str, signature_hex: &str, msg: &[u8]) -> bool {
    let Some(pk_bytes) = decode_hex32(signer_hex) else {
        return false;
    };
    let Ok(pk) = iroh::PublicKey::from_bytes(&pk_bytes) else {
        return false;
    };
    let Some(sig_bytes) = from_hex(signature_hex) else {
        return false;
    };
    let Ok(sig_arr): Result<[u8; 64], _> = sig_bytes.try_into() else {
        return false;
    };
    pk.verify(msg, &iroh::Signature::from_bytes(&sig_arr)).is_ok()
}

pub(crate) fn cors_layer(allow_origin: &str) -> CorsLayer {
    let trimmed = allow_origin.trim();
    let cors = CorsLayer::new()
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers([axum::http::header::CONTENT_TYPE]);

    if trimmed == "*" || trimmed.split(',').any(|s| s.trim() == "*") {
        cors.allow_origin(tower_http::cors::AllowOrigin::any())
    } else {
        let origins: Vec<axum::http::HeaderValue> = trimmed
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        cors.allow_origin(origins)
    }
}

pub(crate) fn ensure_dir(path: &Path) -> PathBuf {
    std::fs::create_dir_all(path).ok();
    path.to_path_buf()
}
