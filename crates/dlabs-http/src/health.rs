//! Health check endpoint for DLabsOS core and legacy sidecar.

use axum::Json;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Health status for the native Rust core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreHealth {
    pub status: String,
}

/// Health status for the legacy PHP backend sidecar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyHealth {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Consolidated health check payload for `GET /_core/up`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpResponse {
    pub status: String,
    pub core: CoreHealth,
    pub legacy: LegacyHealth,
}

/// Probes the legacy backend `/up` endpoint and returns a consolidated health report.
pub async fn check_health(legacy_port: u16) -> (StatusCode, Json<UpResponse>) {
    if legacy_port == 0 {
        return (
            StatusCode::OK,
            Json(UpResponse {
                status: "ok".to_string(),
                core: CoreHealth {
                    status: "ok".to_string(),
                },
                legacy: LegacyHealth {
                    status: "retired".to_string(),
                    status_code: None,
                    error: None,
                },
            }),
        );
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap_or_default();

    let legacy_url = format!("http://127.0.0.1:{legacy_port}/up");

    let legacy_health = match client.get(&legacy_url).send().await {
        Ok(resp) => {
            let code = resp.status().as_u16();
            if resp.status().is_success() {
                LegacyHealth {
                    status: "ok".to_string(),
                    status_code: Some(code),
                    error: None,
                }
            } else {
                LegacyHealth {
                    status: "down".to_string(),
                    status_code: Some(code),
                    error: Some(format!("Legacy returned HTTP {code}")),
                }
            }
        }
        Err(err) => LegacyHealth {
            status: "down".to_string(),
            status_code: None,
            error: Some(err.to_string()),
        },
    };

    let overall_ok = legacy_health.status == "ok";
    let status_code = if overall_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    let response = UpResponse {
        status: if overall_ok {
            "ok".to_string()
        } else {
            "degraded".to_string()
        },
        core: CoreHealth {
            status: "ok".to_string(),
        },
        legacy: legacy_health,
    };

    (status_code, Json(response))
}
