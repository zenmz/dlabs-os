//! HTTP REST API handlers compatible with Laravel Reverb and Pusher Channels protocol.

use crate::auth::{sign_channel, verify_http_signature};
use crate::broadcaster::Broadcaster;
use crate::state::RealtimeState;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
pub struct PublishEventPayload {
    pub name: String,
    pub data: Value,
    pub channels: Option<Vec<String>>,
    pub channel: Option<String>,
    pub socket_id: Option<String>,
}

pub async fn publish_events_handler(
    State(state): State<RealtimeState>,
    AxumPath(app_id): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
    body_str: String,
) -> Response {
    if app_id != state.config.app_id {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No matching application for ID [{app_id}].") })),
        )
            .into_response();
    }

    // Reverb semantics: an unsigned publish is refused, otherwise any web page could post into local channels.
    if !verify_http_signature(
        "POST",
        &format!("/apps/{app_id}/events"),
        &query,
        &body_str,
        &state.config.app_secret,
    ) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Authentication signature invalid." })),
        )
            .into_response();
    }

    let payload: PublishEventPayload = match serde_json::from_str(&body_str) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": format!("Invalid JSON payload: {e}") })),
            )
                .into_response();
        }
    };

    let mut target_channels = payload.channels.unwrap_or_default();
    if let Some(single) = payload.channel
        && !target_channels.contains(&single)
    {
        target_channels.push(single);
    }

    let data_str = if let Value::String(s) = payload.data {
        s
    } else {
        serde_json::to_string(&payload.data).unwrap_or_else(|_| "{}".to_string())
    };

    let broadcaster = Broadcaster::new(state);
    for ch in target_channels {
        broadcaster
            .broadcast_raw(&ch, &payload.name, &data_str, payload.socket_id.as_deref())
            .await;
    }

    (StatusCode::OK, Json(json!({}))).into_response()
}

pub async fn batch_events_handler(
    State(state): State<RealtimeState>,
    AxumPath(app_id): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
    body_str: String,
) -> Response {
    if app_id != state.config.app_id {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No matching application for ID [{app_id}].") })),
        )
            .into_response();
    }

    if !verify_http_signature(
        "POST",
        &format!("/apps/{app_id}/batch_events"),
        &query,
        &body_str,
        &state.config.app_secret,
    ) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Authentication signature invalid." })),
        )
            .into_response();
    }

    let payload: Value = match serde_json::from_str(&body_str) {
        Ok(p) => p,
        Err(e) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": format!("Invalid JSON payload: {e}") })),
            )
                .into_response();
        }
    };
    let batch = payload
        .get("batch")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let broadcaster = Broadcaster::new(state);
    for item in batch {
        let name = item.get("name").and_then(Value::as_str).unwrap_or_default();
        let channel = item.get("channel").and_then(Value::as_str).unwrap_or_default();
        let socket_id = item.get("socket_id").and_then(Value::as_str);

        let data_str = match item.get("data") {
            Some(Value::String(s)) => s.clone(),
            Some(other) => serde_json::to_string(other).unwrap_or_else(|_| "{}".to_string()),
            None => "{}".to_string(),
        };

        if !channel.is_empty() && !name.is_empty() {
            broadcaster
                .broadcast_raw(channel, name, &data_str, socket_id)
                .await;
        }
    }

    (StatusCode::OK, Json(json!({ "batch": [] }))).into_response()
}

pub async fn list_channels_handler(
    State(state): State<RealtimeState>,
    AxumPath(app_id): AxumPath<String>,
) -> Response {
    if app_id != state.config.app_id {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No matching application for ID [{app_id}].") })),
        )
            .into_response();
    }

    let subs = state.channel_subscribers.read().await;
    let mut channels_map = serde_json::Map::new();

    for (ch, set) in subs.iter() {
        if !set.is_empty() {
            channels_map.insert(ch.clone(), json!({ "occupied": true }));
        }
    }

    (
        StatusCode::OK,
        Json(json!({ "channels": channels_map })),
    )
        .into_response()
}

pub async fn channel_info_handler(
    State(state): State<RealtimeState>,
    AxumPath((app_id, channel)): AxumPath<(String, String)>,
) -> Response {
    if app_id != state.config.app_id {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("No matching application for ID [{app_id}].") })),
        )
            .into_response();
    }

    let subs = state.channel_subscribers.read().await;
    let count = subs.get(&channel).map(std::collections::HashSet::len).unwrap_or(0);

    (
        StatusCode::OK,
        Json(json!({
            "occupied": count > 0,
            "user_count": count,
        })),
    )
        .into_response()
}

pub async fn broadcasting_auth_handler(
    State(state): State<RealtimeState>,
    body: String,
) -> Response {
    let mut socket_id = String::new();
    let mut channel_name = String::new();
    let mut channel_data = None;

    if let Ok(json_body) = serde_json::from_str::<Value>(&body) {
        socket_id = json_body.get("socket_id").and_then(Value::as_str).unwrap_or_default().to_string();
        channel_name = json_body.get("channel_name").and_then(Value::as_str).unwrap_or_default().to_string();
        channel_data = json_body.get("channel_data").and_then(Value::as_str).map(|s| s.to_string());
    } else {
        for (k, v) in form_urlencoded::parse(body.as_bytes()) {
            match k.as_ref() {
                "socket_id" => socket_id = v.into_owned(),
                "channel_name" => channel_name = v.into_owned(),
                "channel_data" => channel_data = Some(v.into_owned()),
                _ => {}
            }
        }
    }

    if socket_id.is_empty() || channel_name.is_empty() {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": "socket_id and channel_name are required" })),
        )
            .into_response();
    }

    let auth_str = sign_channel(
        &socket_id,
        &channel_name,
        channel_data.as_deref(),
        &state.config.app_secret,
        &state.config.app_key,
    );

    (StatusCode::OK, Json(json!({ "auth": auth_str }))).into_response()
}

pub async fn health_check_handler() -> Response {
    (StatusCode::OK, Json(json!({ "status": "ok" }))).into_response()
}
