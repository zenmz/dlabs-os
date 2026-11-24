use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    pub issuer: Option<String>,
}

pub async fn get_status(State(_state): State<AppState>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "status_summary": {
                "active_licenses_count": 0,
                "revoked_count": 0,
                "trial_active": false
            },
            "core_gate": false,
            "recovery_surfaces": ["dsystem", "license-center"],
            "freshness": {
                "valid": true,
                "clock_skew_seconds": 0
            }
        })),
    )
        .into_response()
}

pub async fn create_snapshot(State(_state): State<AppState>) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "snapshot_id": uuid::Uuid::new_v4().to_string(),
            "summary": {
                "active_licenses_count": 0,
                "gate_ready": true
            }
        })),
    )
        .into_response()
}

pub async fn get_entitlement(
    State(_state): State<AppState>,
    Path(product_id): Path<String>,
) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "state": "absent",
            "product_id": product_id
        })),
    )
        .into_response()
}

pub async fn get_decision(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
) -> Response {
    let service = state.license_service();
    let decision = service.decide(&product_id, None, None, true);

    (
        StatusCode::OK,
        Json(json!({
            "product_id": decision.product_id,
            "status": decision.status,
            "allowed": decision.allowed,
            "license_id": decision.license_id,
            "effective_expiry": decision.effective_expiry,
            "reason_code": decision.reason_code,
            "trial": decision.trial
        })),
    )
        .into_response()
}

pub async fn require_decision(
    State(state): State<AppState>,
    Path(product_id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let is_xhr = headers
        .get("x-requested-with")
        .and_then(|v: &HeaderValue| v.to_str().ok())
        == Some("XMLHttpRequest");

    if !is_xhr {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "message": "License gate requests must come from this workspace."
            })),
        )
            .into_response();
    }

    let service = state.license_service();
    let decision = service.decide(&product_id, None, None, true);

    (
        StatusCode::OK,
        Json(json!({
            "product_id": decision.product_id,
            "status": decision.status,
            "allowed": decision.allowed,
            "license_id": decision.license_id,
            "effective_expiry": decision.effective_expiry,
            "reason_code": decision.reason_code,
            "trial": decision.trial
        })),
    )
        .into_response()
}

pub async fn get_events(
    State(_state): State<AppState>,
    Query(query): Query<EventsQuery>,
) -> Response {
    let issuer = match query.issuer {
        Some(i) => i,
        None => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "message": "Query param \"issuer\" is required." })),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        Json(json!([
            {
                "event_hash": "sample_hash_01",
                "sequence": 1,
                "action": "issued",
                "status": "valid",
                "license_commitment": "commit_sample_01",
                "issuer": issuer,
                "issued_at": chrono::Utc::now().to_rfc3339()
            }
        ])),
    )
        .into_response()
}
