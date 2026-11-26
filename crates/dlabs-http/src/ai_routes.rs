use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct OneShotPromptPayload {
    pub text: String,
    pub model: Option<String>,
}

pub async fn get_config(State(state): State<AppState>) -> Response {
    let ai = state.ai_config_service();
    (StatusCode::OK, Json(ai.get())).into_response()
}

pub async fn update_config(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let config = state.ai_config_service().update(payload);
    if let Some(pool) = state.pool().await
        && let Err(error) = state.set_setting(&pool, crate::router::AI_SETTING, &config).await
    {
        tracing::error!(%error, "Could not persist the ai setting");
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": "Server Error" }))).into_response();
    }
    (StatusCode::OK, Json(config)).into_response()
}

pub async fn get_status(State(state): State<AppState>) -> Response {
    let ai = state.ai_config_service();
    (StatusCode::OK, Json(ai.provider_status())).into_response()
}

pub async fn prompt_one_shot(
    State(state): State<AppState>,
    Json(payload): Json<OneShotPromptPayload>,
) -> Response {
    let one_shot = state.ai_one_shot_service();
    match one_shot.prompt(&payload.text, payload.model.as_deref()).await {
        Some(reply) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "reply": reply
            })),
        )
            .into_response(),
        None => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "ok": false,
                "error": "AI service disabled or unavailable"
            })),
        )
            .into_response(),
    }
}
