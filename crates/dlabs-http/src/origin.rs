use axum::extract::Request;
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::message::ApiError;

const TRUSTED_FETCH_SITES: [&str; 2] = ["same-origin", "none"];

/// Middleware enforcing browser origin checks identical to Laravel's `VerifyBrowserOrigin`.
pub async fn verify_browser_origin(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let headers = req.headers();

    // 1. Check Sec-Fetch-Site
    if let Some(site_val) = headers.get("sec-fetch-site") {
        let site = site_val.to_str().unwrap_or("").trim().to_ascii_lowercase();
        if !site.is_empty() {
            if TRUSTED_FETCH_SITES.contains(&site.as_str()) {
                return next.run(req).await;
            }
            return ApiError::Forbidden("http.cross_site_rejected".to_string()).into_response();
        }
    }

    // 2. Check Origin header
    let is_mutating = is_mutating_method(&method);

    if let Some(origin_val) = headers.get("origin") {
        let origin = origin_val.to_str().unwrap_or("").trim();

        if origin.eq_ignore_ascii_case("null") {
            if is_mutating {
                return ApiError::Forbidden("http.cross_site_rejected".to_string()).into_response();
            }
            return next.run(req).await;
        }

        if is_same_origin(origin, headers) {
            return next.run(req).await;
        }

        return ApiError::Forbidden("http.cross_site_rejected".to_string()).into_response();
    }

    // 3. For clients without Origin / Sec-Fetch-Site (curl, local dev scripts)
    if is_mutating && !has_preflight_only_marker(headers) {
        return ApiError::Forbidden("http.request_marker_required".to_string()).into_response();
    }

    next.run(req).await
}

fn is_mutating_method(method: &Method) -> bool {
    method != Method::GET && method != Method::HEAD && method != Method::OPTIONS
}

fn has_preflight_only_marker(headers: &HeaderMap) -> bool {
    if headers.contains_key("x-requested-with") || headers.contains_key("x-dlabsos-request") {
        return true;
    }

    if let Some(ct_val) = headers.get("content-type") {
        let ct_str = ct_val.to_str().unwrap_or("");
        let essence = ct_str
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        if essence == "application/json"
            || (essence.starts_with("application/") && essence.ends_with("+json"))
        {
            return true;
        }
    }

    false
}

fn is_same_origin(origin: &str, headers: &HeaderMap) -> bool {
    let claimed = match parse_origin_tuple(origin) {
        Some(t) => t,
        None => return false,
    };

    let host_val = match headers.get("host") {
        Some(h) => h.to_str().unwrap_or("").trim(),
        None => return false,
    };

    if host_val.is_empty()
        || host_val
            .chars()
            .any(|c| c == '/' || c == '\\' || c == '@' || c == '?' || c == '#' || c.is_whitespace())
    {
        return false;
    }

    // Default scheme to http if not https
    let scheme = if origin.starts_with("https://") {
        "https"
    } else {
        "http"
    };

    let host_url = format!("{scheme}://{host_val}");
    let expected = match parse_origin_tuple(&host_url) {
        Some(t) => t,
        None => return false,
    };

    claimed == expected
}

fn parse_origin_tuple(url_str: &str) -> Option<(String, String, u16)> {
    let parsed = url::Url::parse(url_str).ok()?;

    if parsed.username() != ""
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || parsed.path() != "/" && !parsed.path().is_empty()
    {
        return None;
    }

    let scheme = parsed.scheme().to_ascii_lowercase();
    let host = parsed
        .host_str()?
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let port = parsed.port_or_known_default()?;

    Some((scheme, host, port))
}
