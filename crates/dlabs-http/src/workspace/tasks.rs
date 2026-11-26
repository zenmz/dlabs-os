//! Workspace tasks API handlers.

use crate::message::ValidationErrorResponse;
use crate::router::AppState;
use crate::workspace::activities::{count_matching, log_activity};
use axum::Json;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_db::DbPool;
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::HashMap;

pub fn row_to_task_json(row: &sqlx::sqlite::SqliteRow) -> Value {
    let id: i64 = row.try_get("id").unwrap_or(0);
    let uuid: String = row.try_get("uuid").unwrap_or_default();
    let workflow_id: Option<i64> = row.try_get("workflow_id").ok();
    let workflow_step_id: Option<String> = row.try_get("workflow_step_id").ok();
    let title: String = row.try_get("title").unwrap_or_default();
    let description: Option<String> = row.try_get("description").ok();
    let status: String = row.try_get("status").unwrap_or_else(|_| "todo".to_string());
    let priority: String = row
        .try_get("priority")
        .unwrap_or_else(|_| "medium".to_string());
    let due_date: Option<String> = row.try_get("due_date").ok();
    let tags_raw: Option<String> = row.try_get("tags").ok();
    let tags: Value = tags_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let metadata_raw: Option<String> = row.try_get("metadata").ok();
    let metadata: Value = metadata_raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let completed_at: Option<String> = row.try_get("completed_at").ok();
    let created_at: Option<String> = row.try_get("created_at").ok();
    let updated_at: Option<String> = row.try_get("updated_at").ok();

    json!({
        "id": id,
        "uuid": uuid,
        "workflow_id": workflow_id,
        "workflow_step_id": workflow_step_id,
        "title": title,
        "description": description,
        "status": status,
        "priority": priority,
        "due_date": due_date,
        "tags": tags,
        "metadata": metadata,
        "completed_at": completed_at,
        "created_at": created_at,
        "updated_at": updated_at,
    })
}

pub async fn list_tasks(
    State(state): State<AppState>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return (
            StatusCode::OK,
            Json(json!({
                "tasks": [],
                "summary": { "total": 0, "todo": 0, "in_progress": 0, "done": 0 }
            })),
        )
            .into_response();
    };

    let mut sql = "SELECT id, uuid, workflow_id, workflow_step_id, title, description,
                          status, priority, due_date, tags, metadata, completed_at,
                          created_at, updated_at
                   FROM workspace_tasks WHERE 1=1"
        .to_string();

    let mut binds: Vec<String> = Vec::new();

    if let Some(st) = params.get("status").filter(|s| !s.is_empty()) {
        sql.push_str(" AND status = ?");
        binds.push(st.clone());
    }
    if let Some(pr) = params.get("priority").filter(|s| !s.is_empty()) {
        sql.push_str(" AND priority = ?");
        binds.push(pr.clone());
    }
    if let Some(search) = params.get("search").filter(|s| !s.is_empty()) {
        sql.push_str(" AND (title LIKE ? OR description LIKE ?)");
        let pattern = format!("%{search}%");
        binds.push(pattern.clone());
        binds.push(pattern);
    }

    sql.push_str(
        " ORDER BY CASE WHEN status = 'done' THEN 1 ELSE 0 END, due_date ASC, created_at DESC",
    );

    let mut q = sqlx::query(&sql);
    for b in &binds {
        q = q.bind(b);
    }

    let rows = q.fetch_all(pool.inner()).await.unwrap_or_default();
    let tasks: Vec<Value> = rows.iter().map(row_to_task_json).collect();

    let total = count_matching(pool, "SELECT count(*) FROM workspace_tasks", None).await;
    let todo_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_tasks WHERE status = 'todo'",
        None,
    )
    .await;
    let in_progress_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_tasks WHERE status = 'in_progress'",
        None,
    )
    .await;
    let done_count = count_matching(
        pool,
        "SELECT count(*) FROM workspace_tasks WHERE status = 'done'",
        None,
    )
    .await;

    (
        StatusCode::OK,
        Json(json!({
            "tasks": tasks,
            "summary": {
                "total": total,
                "todo": todo_count,
                "in_progress": in_progress_count,
                "done": done_count,
            }
        })),
    )
        .into_response()
}

pub async fn store_task(State(state): State<AppState>, Json(payload): Json<Value>) -> Response {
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

    let status = match payload.get("status").and_then(Value::as_str) {
        Some(s) if matches!(s, "todo" | "in_progress" | "done" | "archived") => s.to_string(),
        Some(_) => {
            errors.insert(
                "status".to_string(),
                vec!["The selected status is invalid.".to_string()],
            );
            "todo".to_string()
        }
        None => "todo".to_string(),
    };

    let priority = match payload.get("priority").and_then(Value::as_str) {
        Some(p) if matches!(p, "low" | "medium" | "high" | "urgent") => p.to_string(),
        Some(_) => {
            errors.insert(
                "priority".to_string(),
                vec!["The selected priority is invalid.".to_string()],
            );
            "medium".to_string()
        }
        None => "medium".to_string(),
    };

    if !errors.is_empty() {
        let first_msg = errors
            .values()
            .next()
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_else(|| "The given data was invalid.".to_string());
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ValidationErrorResponse {
                message: first_msg,
                errors,
            }),
        )
            .into_response();
    }

    let description = payload.get("description").and_then(Value::as_str);
    let due_date = payload.get("due_date").and_then(Value::as_str);
    let tags_str = payload
        .get("tags")
        .and_then(|t| serde_json::to_string(t).ok());
    let metadata_str = payload
        .get("metadata")
        .and_then(|m| serde_json::to_string(m).ok());
    let task_uuid = uuid::Uuid::new_v4().to_string();

    let res = sqlx::query(
        "INSERT INTO workspace_tasks (
            uuid, title, description, status, priority, due_date, tags, metadata,
            completed_at, created_at, updated_at
        ) VALUES (
            ?, ?, ?, ?, ?, ?, ?, ?,
            CASE WHEN ? = 'done' THEN datetime('now') ELSE NULL END,
            datetime('now'), datetime('now')
        )",
    )
    .bind(&task_uuid)
    .bind(&title)
    .bind(description)
    .bind(&status)
    .bind(&priority)
    .bind(due_date)
    .bind(tags_str)
    .bind(metadata_str)
    .bind(&status)
    .execute(pool.inner())
    .await;

    let Ok(result) = res else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let task_id = result.last_insert_rowid();

    log_activity(
        pool,
        "task_created",
        "task",
        Some(task_id),
        Some(&task_uuid),
        "user",
        "Desktop User",
        &format!("Tugas '{title}' dibuat."),
        Some(&json!({ "status": status, "priority": priority })),
        "info",
    )
    .await;

    let row = sqlx::query("SELECT * FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_one(pool.inner())
        .await;

    match row {
        Ok(r) => (StatusCode::CREATED, Json(row_to_task_json(&r))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn find_task_row(pool: &DbPool, target: &str) -> Option<sqlx::sqlite::SqliteRow> {
    if let Ok(id) = target.parse::<i64>() {
        sqlx::query("SELECT * FROM workspace_tasks WHERE id = ? OR uuid = ? LIMIT 1")
            .bind(id)
            .bind(target)
            .fetch_optional(pool.inner())
            .await
            .unwrap_or(None)
    } else {
        sqlx::query("SELECT * FROM workspace_tasks WHERE uuid = ? LIMIT 1")
            .bind(target)
            .fetch_optional(pool.inner())
            .await
            .unwrap_or(None)
    }
}

pub async fn show_task(
    State(state): State<AppState>,
    AxumPath(target): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(row) = find_task_row(pool, &target).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "No query results for model [App\\Models\\WorkspaceTask]." })),
        )
            .into_response();
    };

    (StatusCode::OK, Json(row_to_task_json(&row))).into_response()
}

pub async fn update_task(
    State(state): State<AppState>,
    AxumPath(target): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(row) = find_task_row(pool, &target).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let task_id: i64 = row.try_get("id").unwrap_or(0);
    let task_uuid: String = row.try_get("uuid").unwrap_or_default();
    let old_status: String = row.try_get("status").unwrap_or_else(|_| "todo".to_string());
    let current_title: String = row.try_get("title").unwrap_or_default();

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();

    let title_update = if let Some(t_val) = payload.get("title") {
        match t_val.as_str().map(str::trim) {
            Some(t) if !t.is_empty() && t.len() <= 255 => Some(t.to_string()),
            Some(t) if t.len() > 255 => {
                errors.insert(
                    "title".to_string(),
                    vec!["The title field must not be greater than 255 characters.".to_string()],
                );
                None
            }
            _ => {
                errors.insert(
                    "title".to_string(),
                    vec!["The title field is required.".to_string()],
                );
                None
            }
        }
    } else {
        None
    };

    let status_update = if let Some(s_val) = payload.get("status") {
        match s_val.as_str() {
            Some(s) if matches!(s, "todo" | "in_progress" | "done" | "archived") => {
                Some(s.to_string())
            }
            _ => {
                errors.insert(
                    "status".to_string(),
                    vec!["The selected status is invalid.".to_string()],
                );
                None
            }
        }
    } else {
        None
    };

    let priority_update = if let Some(p_val) = payload.get("priority") {
        match p_val.as_str() {
            Some(p) if matches!(p, "low" | "medium" | "high" | "urgent") => Some(p.to_string()),
            _ => {
                errors.insert(
                    "priority".to_string(),
                    vec!["The selected priority is invalid.".to_string()],
                );
                None
            }
        }
    } else {
        None
    };

    if !errors.is_empty() {
        let first_msg = errors
            .values()
            .next()
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_else(|| "The given data was invalid.".to_string());
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ValidationErrorResponse {
                message: first_msg,
                errors,
            }),
        )
            .into_response();
    }

    let title = title_update.unwrap_or(current_title);
    let status = status_update.unwrap_or_else(|| old_status.clone());
    let priority = priority_update.unwrap_or_else(|| {
        row.try_get("priority")
            .unwrap_or_else(|_| "medium".to_string())
    });

    let description = if payload.get("description").is_some() {
        payload
            .get("description")
            .and_then(Value::as_str)
            .map(ToString::to_string)
    } else {
        row.try_get("description").ok()
    };

    let due_date = if payload.get("due_date").is_some() {
        payload
            .get("due_date")
            .and_then(Value::as_str)
            .map(ToString::to_string)
    } else {
        row.try_get("due_date").ok()
    };

    let tags = if let Some(t) = payload.get("tags") {
        serde_json::to_string(t).ok()
    } else {
        row.try_get("tags").ok()
    };

    let metadata = if let Some(m) = payload.get("metadata") {
        serde_json::to_string(m).ok()
    } else {
        row.try_get("metadata").ok()
    };

    let completed_at_sql = if status == "done" && old_status != "done" {
        "datetime('now')"
    } else if status != "done" {
        "NULL"
    } else {
        "completed_at"
    };

    let update_sql = format!(
        "UPDATE workspace_tasks SET
            title = ?, description = ?, status = ?, priority = ?, due_date = ?,
            tags = ?, metadata = ?, completed_at = {completed_at_sql}, updated_at = datetime('now')
         WHERE id = ?"
    );

    let _ = sqlx::query(&update_sql)
        .bind(&title)
        .bind(description)
        .bind(&status)
        .bind(&priority)
        .bind(due_date)
        .bind(tags)
        .bind(metadata)
        .bind(task_id)
        .execute(pool.inner())
        .await;

    if status != old_status {
        log_activity(
            pool,
            "task_status_changed",
            "task",
            Some(task_id),
            Some(&task_uuid),
            "user",
            "Desktop User",
            &format!("Task '{title}' status changed from {old_status} to {status}."),
            Some(&json!({ "old_status": old_status, "new_status": status })),
            "info",
        )
        .await;
    }
    if status == "done" && old_status != "done" {
        crate::workspace::workflow_relay::report_step_done(&state, pool, task_id).await;
    }
    if status != old_status {
        crate::agent_mesh::report_card_status(&state, pool, task_id, &status).await;
    }

    let updated_row = sqlx::query("SELECT * FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_one(pool.inner())
        .await;

    match updated_row {
        Ok(r) => (StatusCode::OK, Json(row_to_task_json(&r))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn toggle_task(
    State(state): State<AppState>,
    AxumPath(target): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(row) = find_task_row(pool, &target).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let task_id: i64 = row.try_get("id").unwrap_or(0);
    let task_uuid: String = row.try_get("uuid").unwrap_or_default();
    let title: String = row.try_get("title").unwrap_or_default();
    let old_status: String = row.try_get("status").unwrap_or_else(|_| "todo".to_string());
    let new_status = if old_status == "done" { "todo" } else { "done" };

    let completed_sql = if new_status == "done" {
        "datetime('now')"
    } else {
        "NULL"
    };
    let update_sql = format!(
        "UPDATE workspace_tasks SET
            status = ?, completed_at = {completed_sql}, updated_at = datetime('now')
         WHERE id = ?"
    );

    let _ = sqlx::query(&update_sql)
        .bind(new_status)
        .bind(task_id)
        .execute(pool.inner())
        .await;

    log_activity(
        pool,
        "task_status_changed",
        "task",
        Some(task_id),
        Some(&task_uuid),
        "user",
        "Desktop User",
        &format!("Task '{title}' status moved to {new_status}."),
        Some(&json!({ "old_status": old_status, "new_status": new_status })),
        if new_status == "done" {
            "success"
        } else {
            "info"
        },
    )
    .await;
    if new_status == "done" {
        crate::workspace::workflow_relay::report_step_done(&state, pool, task_id).await;
    }
    crate::agent_mesh::report_card_status(&state, pool, task_id, new_status).await;

    let updated_row = sqlx::query("SELECT * FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_one(pool.inner())
        .await;

    match updated_row {
        Ok(r) => (StatusCode::OK, Json(row_to_task_json(&r))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn destroy_task(
    State(state): State<AppState>,
    AxumPath(target): AxumPath<String>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(row) = find_task_row(pool, &target).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let task_id: i64 = row.try_get("id").unwrap_or(0);
    let task_uuid: String = row.try_get("uuid").unwrap_or_default();
    let title: String = row.try_get("title").unwrap_or_default();

    log_activity(
        pool,
        "task_deleted",
        "task",
        Some(task_id),
        Some(&task_uuid),
        "user",
        "Desktop User",
        &format!("Tugas '{title}' dihapus."),
        None,
        "warning",
    )
    .await;

    let _ = sqlx::query("DELETE FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .execute(pool.inner())
        .await;

    (
        StatusCode::OK,
        Json(json!({ "message": "Tugas berhasil dihapus." })),
    )
        .into_response()
}

pub async fn delegate_task(
    State(state): State<AppState>,
    AxumPath(target): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let Some(row) = find_task_row(pool, &target).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let task_id: i64 = row.try_get("id").unwrap_or(0);
    let mut errors: HashMap<String, Vec<String>> = HashMap::new();

    let peer = match payload.get("peer").and_then(Value::as_str) {
        Some(p) if !p.is_empty() => p,
        _ => {
            errors.insert(
                "peer".to_string(),
                vec!["The peer field is required.".to_string()],
            );
            ""
        }
    };

    if !errors.is_empty() {
        let first_msg = errors
            .values()
            .next()
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_else(|| "The given data was invalid.".to_string());
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ValidationErrorResponse {
                message: first_msg,
                errors,
            }),
        )
            .into_response();
    }

    let instructions = payload.get("instructions").and_then(Value::as_str);

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "task_id": task_id,
            "peer": peer,
            "instructions": instructions,
        })),
    )
        .into_response()
}

pub async fn sync_remote_task(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let pool_opt = state.pool().await;
    let Some(pool) = pool_opt.as_ref() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };

    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let uuid = match payload.get("uuid").and_then(Value::as_str) {
        Some(u) if !u.is_empty() => u,
        _ => {
            errors.insert(
                "uuid".to_string(),
                vec!["The uuid field is required.".to_string()],
            );
            ""
        }
    };
    let title = match payload.get("title").and_then(Value::as_str) {
        Some(t) if !t.is_empty() => t,
        _ => {
            errors.insert(
                "title".to_string(),
                vec!["The title field is required.".to_string()],
            );
            ""
        }
    };

    if !errors.is_empty() {
        let first_msg = errors
            .values()
            .next()
            .and_then(|v| v.first())
            .cloned()
            .unwrap_or_else(|| "The given data was invalid.".to_string());
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(ValidationErrorResponse {
                message: first_msg,
                errors,
            }),
        )
            .into_response();
    }

    let description = payload.get("description").and_then(Value::as_str);
    let status = payload
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("todo");
    let priority = payload
        .get("priority")
        .and_then(Value::as_str)
        .unwrap_or("medium");
    let due_date = payload.get("due_date").and_then(Value::as_str);
    let tags_str = payload
        .get("tags")
        .and_then(|t| serde_json::to_string(t).ok());

    let mut meta_map = match payload.get("metadata") {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    };
    meta_map.insert("p2p_shared_board".to_string(), Value::Bool(true));
    let metadata_str = serde_json::to_string(&meta_map).ok();

    let existing = sqlx::query("SELECT * FROM workspace_tasks WHERE uuid = ? LIMIT 1")
        .bind(uuid)
        .fetch_optional(pool.inner())
        .await
        .unwrap_or(None);

    if let Some(row) = existing {
        if let Some(remote_updated) = payload.get("updated_at").and_then(Value::as_str) {
            let local_updated: Option<String> = row.try_get("updated_at").ok();
            if let Some(local) = local_updated
                && local.as_str() > remote_updated
            {
                return (
                    StatusCode::OK,
                    Json(json!({
                        "ok": true,
                        "task": row_to_task_json(&row),
                        "applied": false,
                    })),
                )
                    .into_response();
            }
        }

        let completed_sql = if status == "done" {
            "datetime('now')"
        } else {
            "NULL"
        };
        let update_sql = format!(
            "UPDATE workspace_tasks SET
                title = ?, description = ?, status = ?, priority = ?, due_date = ?,
                tags = ?, metadata = ?, completed_at = {completed_sql}, updated_at = datetime('now')
             WHERE uuid = ?"
        );

        let _ = sqlx::query(&update_sql)
            .bind(title)
            .bind(description)
            .bind(status)
            .bind(priority)
            .bind(due_date)
            .bind(tags_str)
            .bind(metadata_str)
            .bind(uuid)
            .execute(pool.inner())
            .await;

        let updated_row = sqlx::query("SELECT * FROM workspace_tasks WHERE uuid = ?")
            .bind(uuid)
            .fetch_one(pool.inner())
            .await;

        return match updated_row {
            Ok(r) => (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "task": row_to_task_json(&r),
                    "applied": true,
                })),
            )
                .into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    }

    let _ = sqlx::query(
        "INSERT INTO workspace_tasks (
            uuid, title, description, status, priority, due_date, tags, metadata,
            completed_at, created_at, updated_at
        ) VALUES (
            ?, ?, ?, ?, ?, ?, ?, ?,
            CASE WHEN ? = 'done' THEN datetime('now') ELSE NULL END,
            datetime('now'), datetime('now')
        )",
    )
    .bind(uuid)
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(priority)
    .bind(due_date)
    .bind(tags_str)
    .bind(metadata_str)
    .bind(status)
    .execute(pool.inner())
    .await;

    let created_row = sqlx::query("SELECT * FROM workspace_tasks WHERE uuid = ?")
        .bind(uuid)
        .fetch_one(pool.inner())
        .await;

    match created_row {
        Ok(r) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "task": row_to_task_json(&r),
                "applied": true,
            })),
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
