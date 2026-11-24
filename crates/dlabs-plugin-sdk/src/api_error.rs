use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

use crate::http::{IntoResponse, Response};

/// Standard API response message structure matching DLabsOS `ApiMessage`.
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
}

/// Standard plugin API error that formats into an `ApiMessage` response.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, thiserror::Error)]
pub struct ApiError {
    pub status: u16,
    pub key: String,
    pub message: String,
    pub params: Value,
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ApiError({}: {} - {})",
            self.status, self.key, self.message
        )
    }
}

impl ApiError {
    pub fn new(status: u16, key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            status,
            key: key.into(),
            message: message.into(),
            params: Value::Array(Vec::new()),
        }
    }

    pub fn with_params(mut self, params: Value) -> Self {
        self.params = params;
        self
    }

    pub fn bad_request(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(400, key, message)
    }

    pub fn unauthorized(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(401, key, message)
    }

    pub fn forbidden(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(403, key, message)
    }

    pub fn not_found(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(404, key, message)
    }

    pub fn unprocessable(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(422, key, message)
    }

    pub fn internal(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(500, key, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let msg = ApiMessage {
            key: self.key,
            message: self.message,
            params: self.params,
        };
        Response::status_json(self.status, &msg)
    }
}
