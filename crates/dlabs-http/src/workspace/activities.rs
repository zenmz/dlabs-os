//! Workspace activities API handlers and logger.

use crate::router::AppState;
use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_db::DbPool;
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::HashMap;

/// Helper to log a workspace activity to SQLite.
#[allow(clippy::too_many_arguments)]
pub async fn log_activity(
    pool: &DbPool,
    activity_type: &str,
    entity_type: &str,
    entity_id: Option<i64>,
    entity_uuid: Option<&str>,
    actor_type: &str,
    actor_name: &str,
    summary: &str,
    details: Option<&Value>,
    severity: &str,
) {
    let uuid = uuid::Uuid::new_v4().to_string();
    let details_str = details.and_then(|v| serde_json::to_string(v).ok());

    let _ = sqlx::query(
        "INSERT INTO workspace_activities (
            uuid, activity_type, entity_type, entity_id, entity_uuid,
            actor_type, actor_name, summary, details, severity,
            created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, datetime('now'), datetime('now'))",
    )
    .bind(uuid)
    .bind(activity_type)
    .bind(entity_type)
    .bind(entity_id)
    .bind(entity_uuid)
    .bind(actor_type)
    .bind(actor_name)
    .bind(summary)
    .bind(details_str)
    .bind(severity)
    .execute(pool.inner())
    .await;
}

pub fn timeline_variant(severity: &str, activity_type: &str) -> &'static str {
    if severity == "success" || activity_type.ends_with("_completed") {
        "success"
    } else if severity == "error" || activity_type.ends_with("_failed") {
        "danger"
    } else if severity == "warning" || activity_type.ends_with("_paused") {
        "muted"
    } else {
        "default"
    }
}

pub fn entity_icon(entity_type: &str) -> &'static str {
    match entity_type {
        "workflow" => "⚡",
        "task" => "📋",
        "artifact" => "📦",
        "p2p" => "🌐",
        _ => "📌",
    }
}

pub async fn list_activities(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "summary": {
                    "total": 0,
                    "by_actor": { "agent": 0, "user": 0, "system": 0 },
                    "by_entity": { "workflow": 0, "task": 0, "artifact": 0, "p2p": 0 },
                    "by_severity": { "info": 0, "success": 0, "warning": 0, "error": 0 }
                },
                "activities": []
            })),
        )
            .into_response();
    };

    let mut sql = "SELECT id, uuid, activity_type, entity_type, entity_id, entity_uuid,
                          actor_type, actor_name, actor_endpoint_id, summary, details,
                          severity, created_at, updated_at
                   FROM workspace_activities WHERE 1=1"
        .to_string();

    let mut binds: Vec<String> = Vec::new();

    if let Some(et) = params.get("entity_type").filter(|s| !s.is_empty()) {
        sql.push_str(" AND entity_type = ?");
        binds.push(et.clone());
    }
    if let Some(eu) = params.get("entity_uuid").filter(|s| !s.is_empty()) {
        sql.push_str(" AND entity_uuid = ?");
        binds.push(eu.clone());
    }
    if let Some(at) = params.get("activity_type").filter(|s| !s.is_empty()) {
        sql.push_str(" AND activity_type = ?");
        binds.push(at.clone());
    }
    if let Some(act) = params.get("actor_type").filter(|s| !s.is_empty()) {
        sql.push_str(" AND actor_type = ?");
        binds.push(act.clone());
    }
    if let Some(sev) = params.get("severity").filter(|s| !s.is_empty()) {
        sql.push_str(" AND severity = ?");
        binds.push(sev.clone());
    }
    if let Some(since) = params.get("since").filter(|s| !s.is_empty()) {
        sql.push_str(" AND created_at >= ?");
        binds.push(since.clone());
    }

    sql.push_str(" ORDER BY id DESC");

    let limit: i64 = params
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .unwrap_or(50)
        .clamp(1, 200);

    sql.push_str(&format!(" LIMIT {limit}"));

    let mut q = sqlx::query(&sql);
    for b in &binds {
        q = q.bind(b);
    }

    let rows = q.fetch_all(pool.inner()).await.unwrap_or_default();
    let mut activities = Vec::new();

    for row in rows {
        let id: i64 = row.try_get("id").unwrap_or(0);
        let uuid: String = row.try_get("uuid").unwrap_or_default();
        let activity_type: String = row.try_get("activity_type").unwrap_or_default();
        let entity_type: String = row.try_get("entity_type").unwrap_or_default();
        let entity_id: Option<i64> = row.try_get("entity_id").ok();
        let entity_uuid: Option<String> = row.try_get("entity_uuid").ok();
        let actor_type: String = row.try_get("actor_type").unwrap_or_default();
        let actor_name: String = row.try_get("actor_name").unwrap_or_default();
        let actor_endpoint_id: Option<String> = row.try_get("actor_endpoint_id").ok();
        let summary: String = row.try_get("summary").unwrap_or_default();
        let details_raw: Option<String> = row.try_get("details").ok();
        let details: Value = details_raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null);
        let severity: String = row
            .try_get("severity")
            .unwrap_or_else(|_| "info".to_string());
        let created_at: Option<String> = row.try_get("created_at").ok();

        let variant = timeline_variant(&severity, &activity_type);
        let icon = entity_icon(&entity_type);

        activities.push(json!({
            "id": id,
            "uuid": uuid,
            "activity_type": activity_type,
            "entity_type": entity_type,
            "entity_id": entity_id,
            "entity_uuid": entity_uuid,
            "actor_type": actor_type,
            "actor_name": actor_name,
            "actor_endpoint_id": actor_endpoint_id,
            "summary": summary,
            "details": details,
            "severity": severity,
            "timeline_variant": variant,
            "icon": icon,
            "time_ago": null,
            "created_at": created_at,
        }));
    }

    // Summary counts
    let total = count_matching(pool, "SELECT count(*) FROM workspace_activities", None).await;
    let agent_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE actor_type = 'agent'",
        None,
    )
    .await;
    let user_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE actor_type = 'user'",
        None,
    )
    .await;
    let system_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE actor_type = 'system'",
        None,
    )
    .await;

    let workflow_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE entity_type = 'workflow'",
        None,
    )
    .await;
    let task_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE entity_type = 'task'",
        None,
    )
    .await;
    let artifact_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE entity_type = 'artifact'",
        None,
    )
    .await;
    let p2p_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE entity_type = 'p2p'",
        None,
    )
    .await;

    let info_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE severity = 'info'",
        None,
    )
    .await;
    let success_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE severity = 'success'",
        None,
    )
    .await;
    let warning_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE severity = 'warning'",
        None,
    )
    .await;
    let error_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_activities WHERE severity = 'error'",
        None,
    )
    .await;

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "summary": {
                "total": total,
                "by_actor": {
                    "agent": agent_count,
                    "user": user_count,
                    "system": system_count,
                },
                "by_entity": {
                    "workflow": workflow_count,
                    "task": task_count,
                    "artifact": artifact_count,
                    "p2p": p2p_count,
                },
                "by_severity": {
                    "info": info_count,
                    "success": success_count,
                    "warning": warning_count,
                    "error": error_count,
                }
            },
            "activities": activities
        })),
    )
        .into_response()
}

pub async fn get_activity(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Activity not found." })),
        )
            .into_response();
    };

    let row_opt = sqlx::query(
        "SELECT id, uuid, activity_type, entity_type, entity_id, entity_uuid,
                actor_type, actor_name, actor_endpoint_id, summary, details,
                severity, created_at, updated_at
         FROM workspace_activities WHERE uuid = ? LIMIT 1",
    )
    .bind(&uuid)
    .fetch_optional(pool.inner())
    .await
    .unwrap_or(None);

    let Some(row) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Activity not found." })),
        )
            .into_response();
    };

    let id: i64 = row.try_get("id").unwrap_or(0);
    let activity_type: String = row.try_get("activity_type").unwrap_or_default();
    let entity_type: String = row.try_get("entity_type").unwrap_or_default();
    let entity_id: Option<i64> = row.try_get("entity_id").ok();
    let entity_uuid: Option<String> = row.try_get("entity_uuid").ok();
    let actor_type: String = row.try_get("actor_type").unwrap_or_default();
    let actor_name: String = row.try_get("actor_name").unwrap_or_default();
    let actor_endpoint_id: Option<String> = row.try_get("actor_endpoint_id").ok();
    let summary: String = row.try_get("summary").unwrap_or_default();
    let details_raw: Option<String> = row.try_get("details").ok();
    let details: Value = details_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let severity: String = row
        .try_get("severity")
        .unwrap_or_else(|_| "info".to_string());
    let created_at: Option<String> = row.try_get("created_at").ok();

    let variant = timeline_variant(&severity, &activity_type);
    let icon = entity_icon(&entity_type);

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "activity": {
                "id": id,
                "uuid": uuid,
                "activity_type": activity_type,
                "entity_type": entity_type,
                "entity_id": entity_id,
                "entity_uuid": entity_uuid,
                "actor_type": actor_type,
                "actor_name": actor_name,
                "actor_endpoint_id": actor_endpoint_id,
                "summary": summary,
                "details": details,
                "severity": severity,
                "timeline_variant": variant,
                "icon": icon,
                "created_at": created_at,
            }
        })),
    )
        .into_response()
}

pub async fn count_matching(pool: &DbPool, sql: &str, bind: Option<&str>) -> i64 {
    let mut q = sqlx::query_scalar::<_, i64>(sql);
    if let Some(b) = bind {
        q = q.bind(b);
    }
    q.fetch_one(pool.inner()).await.unwrap_or(0)
}
