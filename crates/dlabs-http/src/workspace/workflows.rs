//! Workspace workflows API handlers.

use crate::message::ValidationErrorResponse;
use crate::router::AppState;
use crate::workspace::activities::{count_matching, log_activity};
use crate::workspace::iso_now;
use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::HashMap;
use crate::workspace::workflow_relay;
use dlabs_db::DbPool;

pub fn default_pipeline() -> Vec<Value> {
    vec![
        json!({
            "step_id": "step_1_architect",
            "role": "architect",
            "title": "Spesifikasi & Rencana Arsitektur",
            "instructions": "Rancang arsitektur sistem, skema data, dan batasan teknis.",
            "status": "in_progress",
            "started_at": iso_now(),
            "completed_at": null,
            "output": null,
        }),
        json!({
            "step_id": "step_2_backend",
            "role": "backend",
            "title": "Implementasi Backend & API",
            "instructions": "Buat migrasi database, model, service logic, dan endpoint API.",
            "status": "pending",
            "started_at": null,
            "completed_at": null,
            "output": null,
        }),
        json!({
            "step_id": "step_3_frontend",
            "role": "frontend",
            "title": "Implementasi Frontend & UI",
            "instructions": "Buat komponen antarmuka Svelte, store reaktif, dan integrasi API.",
            "status": "pending",
            "started_at": null,
            "completed_at": null,
            "output": null,
        }),
        json!({
            "step_id": "step_4_qa",
            "role": "qa",
            "title": "Verifikasi & Pengujian Kualitas",
            "instructions": "Jalankan automated test suite, verifikasi edge cases, dan konfirmasi kelayakan rilis.",
            "status": "pending",
            "started_at": null,
            "completed_at": null,
            "output": null,
        }),
    ]
}

fn row_to_workflow_summary(row: &sqlx::sqlite::SqliteRow) -> Value {
    let id: i64 = row.try_get("id").unwrap_or(0);
    let uuid: String = row.try_get("uuid").unwrap_or_default();
    let title: String = row.try_get("title").unwrap_or_default();
    let description: Option<String> = row.try_get("description").ok();
    let status: String = row
        .try_get("status")
        .unwrap_or_else(|_| "active".to_string());
    let current_step_index: i64 = row.try_get("current_step_index").unwrap_or(0);
    let steps_raw: Option<String> = row.try_get("steps").ok();
    let steps: Vec<Value> = steps_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let total_steps = steps.len();
    let current_step = steps
        .get(current_step_index as usize)
        .cloned()
        .unwrap_or(Value::Null);
    let created_by: Option<String> = row.try_get("created_by").ok();
    let completed_at: Option<String> = row.try_get("completed_at").ok();
    let created_at: Option<String> = row.try_get("created_at").ok();

    json!({
        "id": id,
        "uuid": uuid,
        "title": title,
        "description": description,
        "status": status,
        "current_step_index": current_step_index,
        "total_steps": total_steps,
        "current_step": current_step,
        "created_by": created_by,
        "completed_at": completed_at,
        "created_at": created_at,
    })
}

pub async fn list_workflows(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "summary": { "total": 0, "active": 0, "completed": 0 },
                "workflows": []
            })),
        )
            .into_response();
    };

    let mut sql = "SELECT * FROM workspace_workflows WHERE 1=1".to_string();
    let mut binds: Vec<String> = Vec::new();

    if let Some(st) = params
        .get("status")
        .filter(|s| matches!(s.as_str(), "active" | "completed" | "paused" | "failed"))
    {
        sql.push_str(" AND status = ?");
        binds.push(st.clone());
    }

    sql.push_str(" ORDER BY id DESC LIMIT 50");

    let mut q = sqlx::query(&sql);
    for b in &binds {
        q = q.bind(b);
    }

    let rows = q.fetch_all(pool.inner()).await.unwrap_or_default();
    let workflows: Vec<Value> = rows.iter().map(row_to_workflow_summary).collect();

    let total = count_matching(pool, "SELECT count(*) FROM workspace_workflows", None).await;
    let active = count_matching(
        pool,
        "SELECT count(*) FROM workspace_workflows WHERE status = 'active'",
        None,
    )
    .await;
    let completed = count_matching(
        pool,
        "SELECT count(*) FROM workspace_workflows WHERE status = 'completed'",
        None,
    )
    .await;

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "summary": {
                "total": total,
                "active": active,
                "completed": completed,
            },
            "workflows": workflows
        })),
    )
        .into_response()
}

pub async fn store_workflow(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let title = match payload.get("title").and_then(Value::as_str).map(str::trim) {
        Some(t) if !t.is_empty() && t.len() <= 255 => t.to_string(),
        Some(t) if t.len() > 255 => {
            errors.insert(
                "title".to_string(),
                vec!["The title field must not be greater than 255 characters.".to_string()],
            );
            String::new()
        }
        _ => {
            errors.insert(
                "title".to_string(),
                vec!["The title field is required.".to_string()],
            );
            String::new()
        }
    };

    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let description = payload.get("description").and_then(Value::as_str);
    let initial_context = payload
        .get("initial_context")
        .cloned()
        .unwrap_or_else(|| json!({ "step_outputs": {} }));

    let assignees = match payload.get("assignees") {
        Some(Value::Object(map)) => map.clone(),
        _ => serde_json::Map::new(),
    };
    let steps = match workflow_relay::steps_for(&state, &assignees).await {
        Ok(steps) => steps,
        Err(error) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "ok": false, "error": error })),
            )
                .into_response();
        }
    };
    let steps_json = serde_json::to_string(&steps).unwrap_or_else(|_| "[]".to_string());
    let context_json = serde_json::to_string(&initial_context).unwrap_or_else(|_| "{}".to_string());
    let wf_uuid = uuid::Uuid::new_v4().to_string();

    let res = sqlx::query(
        "INSERT INTO workspace_workflows (
            uuid, title, description, status, current_step_index, steps, context,
            created_by, created_at, updated_at
        ) VALUES (?, ?, ?, 'active', 0, ?, ?, 'Desktop User', datetime('now'), datetime('now'))",
    )
    .bind(&wf_uuid)
    .bind(&title)
    .bind(description)
    .bind(steps_json)
    .bind(context_json)
    .execute(pool.inner())
    .await;

    let Ok(result) = res else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let wf_id = result.last_insert_rowid();

    log_activity(
        pool,
        "workflow_started",
        "workflow",
        Some(wf_id),
        Some(&wf_uuid),
        "user",
        "Desktop User",
        &format!("Alur kerja '{title}' dimulai."),
        Some(&json!({ "total_steps": 4 })),
        "info",
    )
    .await;

    workflow_relay::start(&state, pool, wf_id).await;
    let steps: Vec<Value> = sqlx::query_scalar::<_, String>("SELECT steps FROM workspace_workflows WHERE id = ?")
        .bind(wf_id)
        .fetch_optional(pool.inner())
        .await
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(steps);

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "workflow": {
                "id": wf_id,
                "uuid": wf_uuid,
                "title": title,
                "description": description,
                "status": "active",
                "current_step_index": 0,
                "steps": steps,
                "context": initial_context,
                "created_by": "Desktop User",
            }
        })),
    )
        .into_response()
}

pub async fn show_workflow(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response();
    };

    let row_opt = sqlx::query("SELECT * FROM workspace_workflows WHERE uuid = ? LIMIT 1")
        .bind(&uuid)
        .fetch_optional(pool.inner())
        .await
        .unwrap_or(None);

    let Some(row) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response();
    };

    let id: i64 = row.try_get("id").unwrap_or(0);
    let title: String = row.try_get("title").unwrap_or_default();
    let description: Option<String> = row.try_get("description").ok();
    let status: String = row
        .try_get("status")
        .unwrap_or_else(|_| "active".to_string());
    let current_step_index: i64 = row.try_get("current_step_index").unwrap_or(0);
    let steps_raw: Option<String> = row.try_get("steps").ok();
    let steps: Vec<Value> = steps_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let context_raw: Option<String> = row.try_get("context").ok();
    let context: Value = context_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));
    let created_by: Option<String> = row.try_get("created_by").ok();
    let completed_at: Option<String> = row.try_get("completed_at").ok();
    let created_at: Option<String> = row.try_get("created_at").ok();

    // Associated tasks
    let task_rows = sqlx::query("SELECT * FROM workspace_tasks WHERE workflow_id = ?")
        .bind(id)
        .fetch_all(pool.inner())
        .await
        .unwrap_or_default();

    let tasks: Vec<Value> = task_rows
        .iter()
        .map(crate::workspace::tasks::row_to_task_json)
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "workflow": {
                "id": id,
                "uuid": uuid,
                "title": title,
                "description": description,
                "status": status,
                "current_step_index": current_step_index,
                "total_steps": steps.len(),
                "steps": steps,
                "context": context,
                "created_by": created_by,
                "tasks": tasks,
                "completed_at": completed_at,
                "created_at": created_at,
            }
        })),
    )
        .into_response()
}

/// Completes the active step with `output` and moves to the next one; `Some(true)` while the workflow stays active.
pub async fn mark_step_advanced(pool: &DbPool, id: i64, output: &Value) -> Option<bool> {
    let row = sqlx::query("SELECT * FROM workspace_workflows WHERE id = ? LIMIT 1")
        .bind(id)
        .fetch_optional(pool.inner())
        .await
        .ok()??;
    let uuid: String = row.try_get("uuid").unwrap_or_default();
    let title: String = row.try_get("title").unwrap_or_default();
    let current_idx: usize = row.try_get::<i64, _>("current_step_index").unwrap_or(0) as usize;
    let steps_raw: Option<String> = row.try_get("steps").ok();
    let mut steps: Vec<Value> = steps_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    if let Some(step) = steps.get_mut(current_idx) {
        step["status"] = json!("completed");
        step["completed_at"] = json!(iso_now());
        step["output"] = output.clone();
    }

    let next_idx = current_idx + 1;
    let (new_status, new_idx) = if next_idx < steps.len() {
        if let Some(next_step) = steps.get_mut(next_idx) {
            next_step["status"] = json!("in_progress");
            next_step["started_at"] = json!(iso_now());
        }
        ("active", next_idx)
    } else {
        ("completed", current_idx)
    };

    let steps_str = serde_json::to_string(&steps).unwrap_or_else(|_| "[]".to_string());
    let completed_sql = if new_status == "completed" {
        "datetime('now')"
    } else {
        "NULL"
    };

    let update_sql = format!(
        "UPDATE workspace_workflows SET
            current_step_index = ?, steps = ?, status = ?, completed_at = {completed_sql}, updated_at = datetime('now')
         WHERE id = ?"
    );

    let _ = sqlx::query(&update_sql)
        .bind(new_idx as i64)
        .bind(steps_str)
        .bind(new_status)
        .bind(id)
        .execute(pool.inner())
        .await;

    log_activity(
        pool,
        if new_status == "completed" {
            "workflow_completed"
        } else {
            "workflow_step_advanced"
        },
        "workflow",
        Some(id),
        Some(&uuid),
        "system",
        "Workflow Engine",
        &format!("Alur kerja '{title}' melangkah."),
        None,
        "info",
    )
    .await;

    Some(new_status == "active")
}

pub async fn advance_workflow(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let row_opt = sqlx::query("SELECT * FROM workspace_workflows WHERE uuid = ? LIMIT 1")
        .bind(&uuid)
        .fetch_optional(pool.inner())
        .await
        .unwrap_or(None);

    let Some(row) = row_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response();
    };

    let id: i64 = row.try_get("id").unwrap_or(0);
    let current_idx: usize = row.try_get::<i64, _>("current_step_index").unwrap_or(0) as usize;
    let task_id = row
        .try_get::<Option<String>, _>("steps")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
        .and_then(|steps| steps.get(current_idx).and_then(|s| s["task_id"].as_i64()));

    mark_step_advanced(pool, id, &payload).await;
    workflow_relay::close_task(pool, task_id).await;
    workflow_relay::dispatch_current_step(&state, pool, id).await;

    let Some(row) = sqlx::query("SELECT * FROM workspace_workflows WHERE id = ?")
        .bind(id)
        .fetch_optional(pool.inner())
        .await
        .ok()
        .flatten()
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let steps: Vec<Value> = row
        .try_get::<Option<String>, _>("steps")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "workflow": {
                "id": id,
                "uuid": uuid,
                "current_step_index": row.try_get::<i64, _>("current_step_index").unwrap_or(0),
                "status": row.try_get::<String, _>("status").unwrap_or_default(),
                "steps": steps,
            }
        })),
    )
        .into_response()
}

pub async fn pause_workflow(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let res = sqlx::query("UPDATE workspace_workflows SET status = 'paused', updated_at = datetime('now') WHERE uuid = ?")
        .bind(&uuid)
        .execute(pool.inner())
        .await;

    match res {
        Ok(r) if r.rows_affected() > 0 => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "workflow": {
                    "uuid": uuid,
                    "status": "paused",
                }
            })),
        )
            .into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response(),
    }
}

pub async fn resume_workflow(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let res = sqlx::query("UPDATE workspace_workflows SET status = 'active', updated_at = datetime('now') WHERE uuid = ?")
        .bind(&uuid)
        .execute(pool.inner())
        .await;

    match res {
        Ok(r) if r.rows_affected() > 0 => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "workflow": {
                    "uuid": uuid,
                    "status": "active",
                }
            })),
        )
            .into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response(),
    }
}
