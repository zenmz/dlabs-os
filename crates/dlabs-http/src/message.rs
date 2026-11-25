use std::collections::HashMap;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Standard API response message structure matching Laravel's `App\Support\ApiMessage`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiMessage {
    pub message: String,
    pub key: String,
    pub params: Value,
}

impl ApiMessage {
    pub fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
            params: Value::Array(Vec::new()),
        }
    }

    pub fn with_params(key: impl Into<String>, message: impl Into<String>, params: Value) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
            params,
        }
    }

    pub fn response(
        status: StatusCode,
        key: impl Into<String>,
        message: impl Into<String>,
    ) -> (StatusCode, Json<Self>) {
        (status, Json(Self::new(key, message)))
    }
}

/// Standard 422 validation error response matching Laravel's validation error envelope.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationErrorResponse {
    pub message: String,
    pub errors: HashMap<String, Vec<String>>,
}

impl ValidationErrorResponse {
    pub fn new(
        message: impl Into<String>,
        errors: HashMap<String, Vec<String>>,
    ) -> (StatusCode, Json<Self>) {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(Self {
                message: message.into(),
                errors,
            }),
        )
    }
}

/// Typed API errors that map into status codes and ApiMessage payloads.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Unprocessable Entity: {0}")]
    Unprocessable(String),

    #[error("Not Found: {0}")]
    NotFound(String),

    #[error("Internal Server Error: {0}")]
    Internal(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::Forbidden(key) => {
                let msg = match key.as_str() {
                    "http.cross_site_rejected" => "Cross-site request rejected.",
                    "http.request_marker_required" => {
                        "Request rejected: send Content-Type: application/json or an X-DLabsOS-Request header."
                    }
                    _ => "Forbidden.",
                };
                (StatusCode::FORBIDDEN, Json(ApiMessage::new(key, msg))).into_response()
            }
            ApiError::Unprocessable(key) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(ApiMessage::new(key, "Unprocessable entity.")),
            )
                .into_response(),
            ApiError::NotFound(key) => (
                StatusCode::NOT_FOUND,
                Json(ApiMessage::new(key, "Resource not found.")),
            )
                .into_response(),
            ApiError::Internal(err) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiMessage::new("server.internal_error", err)),
            )
                .into_response(),
        }
    }
}
