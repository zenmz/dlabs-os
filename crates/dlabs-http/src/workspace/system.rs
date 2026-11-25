//! Workspace system health and daemon API handlers.

use axum::Json;
use axum::extract::{Path as AxumPath, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::collections::HashMap;

fn get_runner_base() -> String {
    std::env::var("RUNNER_DAEMON_BASE")
        .or_else(|_| std::env::var("DRUNNER_URL"))
        .unwrap_or_else(|_| "http://127.0.0.1:3034".to_string())
        .trim_end_matches('/')
        .to_string()
}

pub fn get_system_metrics() -> Value {
    let now = crate::workspace::iso_now();
    let load_avg = vec![0.1, 0.1, 0.1];

    let os_family = match std::env::consts::OS {
        "macos" => "Darwin",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };

    json!({
        "php_version": "8.3.0",
        "os_family": os_family,
        "os_description": format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH),
        "server_time": now,
        "memory": {
            "current_bytes": 32 * 1024 * 1024_i64,
            "current_formatted": "32 MB",
            "peak_bytes": 64 * 1024 * 1024_i64,
            "peak_formatted": "64 MB",
            "limit": "512M",
        },
        "disk": {
            "total_bytes": 500 * 1024 * 1024 * 1024_i64,
            "total_formatted": "500 GB",
            "free_bytes": 400 * 1024 * 1024 * 1024_i64,
            "free_formatted": "400 GB",
            "used_bytes": 100 * 1024 * 1024 * 1024_i64,
            "used_formatted": "100 GB",
            "used_percent": 20.0,
        },
        "load_average": load_avg,
    })
}

pub async fn list_daemons() -> Response {
    let runner_base = get_runner_base();
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{runner_base}/units"))
        .timeout(std::time::Duration::from_millis(800))
        .send()
        .await;

    if let Ok(res) = resp
        && res.status().is_success()
        && let Ok(units) = res.json::<Value>().await
    {
        return (StatusCode::OK, Json(units)).into_response();
    }

    (
        StatusCode::OK,
        Json(json!({
            "runner_installed": false,
            "runner_online": false,
            "runner_url": runner_base,
            "summary": { "total": 0, "running": 0, "failed": 0, "stopped": 0 },
            "daemons": [],
            "system": get_system_metrics(),
            "message": "drunnerd is not installed on this machine (run php artisan runner:install)",
        })),
    )
        .into_response()
}

pub async fn get_daemon(AxumPath(slug): AxumPath<String>) -> Response {
    let runner_base = get_runner_base();
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{runner_base}/units/{slug}"))
        .timeout(std::time::Duration::from_millis(800))
        .send()
        .await;

    if let Ok(res) = resp
        && res.status().is_success()
        && let Ok(unit) = res.json::<Value>().await
    {
        return (StatusCode::OK, Json(unit)).into_response();
    }

    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("Daemon unit '{slug}' not found") })),
    )
        .into_response()
}

pub async fn daemon_action(
    AxumPath(slug): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let action = payload
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("restart");
    let allowed = ["start", "stop", "restart", "run"];
    if !allowed.contains(&action) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("Unsupported action: {action}. Options: start, stop, restart, run")
            })),
        )
            .into_response();
    }

    let runner_base = get_runner_base();
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("{runner_base}/units/{slug}/{action}"))
        .timeout(std::time::Duration::from_millis(800))
        .send()
        .await;

    match resp {
        Ok(res) if res.status().is_success() => {
            let res_body: Value = res.json().await.unwrap_or(Value::Null);
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "message": format!("Action '{action}' sent to daemon '{slug}'"),
                    "result": res_body,
                })),
            )
                .into_response()
        }
        _ => (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "ok": false,
                "error": format!("drunnerd is not answering at {runner_base}"),
            })),
        )
            .into_response(),
    }
}

pub async fn daemon_logs(
    AxumPath(slug): AxumPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let tail: i64 = params
        .get("tail")
        .and_then(|t| t.parse::<i64>().ok())
        .unwrap_or(200)
        .clamp(10, 1000);

    let runner_base = get_runner_base();
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{runner_base}/units/{slug}/logs?tail={tail}"))
        .timeout(std::time::Duration::from_millis(800))
        .send()
        .await;

    if let Ok(res) = resp
        && res.status().is_success()
        && let Ok(logs) = res.json::<Value>().await
    {
        return (StatusCode::OK, Json(logs)).into_response();
    }

    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "error": format!("drunnerd is not answering at {runner_base}"),
        })),
    )
        .into_response()
}

pub async fn system_metrics() -> Response {
    (StatusCode::OK, Json(get_system_metrics())).into_response()
}
