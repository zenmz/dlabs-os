use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;

/// Resolved locale for request translation and localization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedLocale(pub String);

/// Middleware negotiating requested language locale between `en` and `id` (default: `en`).
pub async fn locale_negotiation_middleware(mut req: Request, next: Next) -> Response {
    let mut locale = req
        .headers()
        .get("x-locale")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase());

    if locale.is_none()
        && let Some(query) = req.uri().query()
    {
        for param in query.split('&') {
            if let Some(val) = param.strip_prefix("locale=") {
                locale = Some(val.to_ascii_lowercase());
                break;
            }
        }
    }

    if locale.is_none()
        && let Some(val) = req
            .headers()
            .get("accept-language")
            .and_then(|v| v.to_str().ok())
        && val.contains("id")
    {
        locale = Some("id".to_string());
    }

    let resolved = match locale.as_deref() {
        Some("id") => "id",
        _ => "en",
    };

    req.extensions_mut()
        .insert(ResolvedLocale(resolved.to_string()));

    let mut response = next.run(req).await;
    if let Ok(h_val) = HeaderValue::from_str(resolved) {
        response.headers_mut().insert("content-language", h_val);
    }
    response
}
