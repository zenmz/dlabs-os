use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub expected_token: Option<String>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

impl AuthConfig {
    pub fn new(token: Option<String>) -> Self {
        let token = token.and_then(|t| {
            let trimmed = t.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });
        Self {
            expected_token: token,
        }
    }

    pub fn from_env() -> Self {
        let token = std::env::var("AICHAT_MCP_TOKEN")
            .ok()
            .and_then(|t| {
                let trimmed = t.trim().to_string();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                }
            });
        Self {
            expected_token: token,
        }
    }

    pub fn is_token_valid(&self, headers: &HeaderMap) -> bool {
        let expected = match &self.expected_token {
            Some(token) if !token.is_empty() => token,
            _ => return true, // If no token configured, authentication is skipped
        };

        let auth_header = match headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
            Some(h) => h,
            None => return false,
        };

        let provided = if let Some(token) = auth_header.strip_prefix("Bearer ") {
            token.trim()
        } else {
            return false;
        };

        constant_time_eq(expected.as_bytes(), provided.as_bytes())
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut res = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        res |= x ^ y;
    }
    res == 0
}

pub async fn verify_mcp_token_middleware(
    auth_config: AuthConfig,
    request: Request,
    next: Next,
) -> Response {
    if !auth_config.is_token_valid(request.headers()) {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::CONTENT_TYPE, "application/json")],
            Body::from(json!({ "error": "Unauthorized" }).to_string()),
        )
            .into_response();
    }

    next.run(request).await
}
