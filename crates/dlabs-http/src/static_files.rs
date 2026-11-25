//! Static file serving for Vite build assets, storage, favicon, and robots.

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use std::path::Path;

/// Safely serves a static file within an allowed base directory.
pub async fn serve_static_file(
    base_dir: &Path,
    relative_path: &str,
    is_immutable: bool,
) -> Response {
    // Prevent directory traversal
    let clean_path = relative_path.trim_start_matches('/');
    let target_path = base_dir.join(clean_path);

    let Ok(canonical_base) = base_dir.canonicalize() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Ok(canonical_target) = target_path.canonicalize() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    if !canonical_target.starts_with(&canonical_base) || !canonical_target.is_file() {
        return StatusCode::NOT_FOUND.into_response();
    }

    let Ok(contents) = tokio::fs::read(&canonical_target).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mime = mime_guess_from_path(&canonical_target);
    let mut headers = HeaderMap::new();

    if let Ok(v) = HeaderValue::from_str(mime) {
        headers.insert(CONTENT_TYPE, v);
    }

    let cache_control = if is_immutable {
        HeaderValue::from_static("public, max-age=31536000, immutable")
    } else {
        HeaderValue::from_static("no-cache")
    };

    headers.insert(CACHE_CONTROL, cache_control);

    (StatusCode::OK, headers, contents).into_response()
}

/// Helper to detect MIME type from file extension.
#[must_use]
pub fn mime_guess_from_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
