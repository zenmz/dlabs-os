use crate::order::{OrderRecord, OrderRecords, OrderStatus, OrderStore};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
pub struct CommerceState {
    pub order_store: Arc<dyn OrderStore>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateOrderPayload {
    pub order_id: String,
    pub seller_endpoint_id: String,
    pub request_json: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportPaymentPayload {
    pub transfer_reference: String,
    pub transfer_time_claimed: i64,
    pub amount_claimed: i64,
    pub proof_blob_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CancelOrderPayload {
    pub reason_code: Option<String>,
}

pub fn commerce_router(state: CommerceState) -> Router {
    Router::new()
        .route("/orders", get(list_orders).post(store_order))
        .route("/orders/{order_id}/report-payment", post(report_payment))
        .route("/orders/{order_id}/cancel", post(cancel_order))
        .with_state(state)
}

async fn list_orders(State(state): State<CommerceState>) -> Response {
    let orders = state.order_store.list_by_role("buyer");
    Json(orders).into_response()
}

async fn store_order(
    State(state): State<CommerceState>,
    Json(payload): Json<CreateOrderPayload>,
) -> Response {
    let now = chrono::Utc::now().timestamp();
    let record = OrderRecord::new_submitted_buyer(
        payload.order_id,
        payload.seller_endpoint_id,
        payload.request_json,
        now,
    );

    match state.order_store.save(record) {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn report_payment(
    State(state): State<CommerceState>,
    Path(order_id): Path<String>,
    Json(payload): Json<ReportPaymentPayload>,
) -> Response {
    let mut record = match OrderRecords::require(state.order_store.as_ref(), &order_id, "buyer") {
        Ok(rec) => rec,
        Err(_) => return (StatusCode::NOT_FOUND, Json(json!({ "error": "Order not found" }))).into_response(),
    };

    let sm = OrderRecords::state_machine_for(&record);
    let from_status = match record.status_enum() {
        Some(s) => s,
        None => return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Unknown current status" }))).into_response(),
    };

    if let Err(e) = sm.assert_allows(from_status, OrderStatus::PaymentReported) {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": e.to_string() }))).into_response();
    }

    record.status = OrderStatus::PaymentReported.as_str().to_string();
    record.payment_reported_json = Some(json!({
        "transfer_reference": payload.transfer_reference,
        "transfer_time_claimed": payload.transfer_time_claimed,
        "amount_claimed": payload.amount_claimed,
        "proof_blob_id": payload.proof_blob_id,
    }));
    record.updated_at = Some(chrono::Utc::now().timestamp());

    match state.order_store.save(record) {
        Ok(saved) => Json(saved).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn cancel_order(
    State(state): State<CommerceState>,
    Path(order_id): Path<String>,
    Json(payload): Json<CancelOrderPayload>,
) -> Response {
    let mut record = match OrderRecords::require(state.order_store.as_ref(), &order_id, "buyer") {
        Ok(rec) => rec,
        Err(_) => return (StatusCode::NOT_FOUND, Json(json!({ "error": "Order not found" }))).into_response(),
    };

    let sm = OrderRecords::state_machine_for(&record);
    let from_status = match record.status_enum() {
        Some(s) => s,
        None => return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Unknown current status" }))).into_response(),
    };

    if let Err(e) = sm.assert_allows(from_status, OrderStatus::Cancelled) {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "error": e.to_string() }))).into_response();
    }

    record.status = OrderStatus::Cancelled.as_str().to_string();
    record.reason_code = payload.reason_code;
    record.updated_at = Some(chrono::Utc::now().timestamp());

    match state.order_store.save(record) {
        Ok(saved) => Json(saved).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
