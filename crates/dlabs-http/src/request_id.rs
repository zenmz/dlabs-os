use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;
use uuid::Uuid;

/// Request identifier attached to request extensions and returned in headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestId(pub String);

/// Middleware ensuring every request has a traceable `X-Request-Id`.
pub async fn request_id_middleware(mut req: Request, next: Next) -> Response {
    let id_str = if let Some(val) = req.headers().get("x-request-id") {
        val.to_str()
            .ok()
            .filter(|s| !s.is_empty())
            .map(String::from)
    } else {
        None
    }
    .unwrap_or_else(|| Uuid::new_v4().to_string());

    req.extensions_mut().insert(RequestId(id_str.clone()));

    let mut response = next.run(req).await;

    if let Ok(val) = HeaderValue::from_str(&id_str) {
        response.headers_mut().insert("x-request-id", val);
    }

    response
}
