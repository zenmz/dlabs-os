//! Workspace workflow artifacts API handlers.

use crate::message::ValidationErrorResponse;
use crate::router::AppState;
use crate::workspace::activities::log_activity;
use crate::workspace::iso_now;
use axum::Json;
use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub fn detect_mime_type(name: &str) -> &'static str {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "md" | "markdown" => "text/markdown",
        "json" => "application/json",
        "diff" | "patch" => "text/x-diff",
        "js" => "application/javascript",
        "ts" => "text/typescript",
        "html" => "text/html",
        "css" => "text/css",
        "txt" => "text/plain",
        "xml" => "application/xml",
        "yml" | "yaml" => "application/yaml",
        _ => "text/plain",
    }
}

pub fn is_textual(mime: &str, name: &str) -> bool {
    let mime_lower = mime.to_ascii_lowercase();
    if mime_lower.starts_with("text/") {
        return true;
    }
    if matches!(
        mime_lower.as_str(),
        "application/json"
            | "application/xml"
            | "application/javascript"
            | "application/x-yaml"
            | "application/yaml"
    ) {
        return true;
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "md" | "txt"
            | "diff"
            | "patch"
            | "json"
            | "yaml"
            | "yml"
            | "js"
            | "ts"
            | "svelte"
            | "php"
            | "rs"
            | "py"
            | "sh"
            | "css"
            | "html"
    )
}

pub fn is_diff(mime: &str, name: &str) -> bool {
    let mime_lower = mime.to_ascii_lowercase();
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    mime_lower.contains("diff") || matches!(ext.as_str(), "diff" | "patch")
}

pub fn is_markdown(mime: &str, name: &str) -> bool {
    let mime_lower = mime.to_ascii_lowercase();
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    mime_lower.contains("markdown") || ext == "md"
}

pub fn is_json(mime: &str, name: &str) -> bool {
    let mime_lower = mime.to_ascii_lowercase();
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    mime_lower.contains("json") || ext == "json"
}

pub fn is_image(mime: &str) -> bool {
    mime.to_ascii_lowercase().starts_with("image/")
}

pub fn formatted_size(bytes: i64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1048576 {
        let kb = (bytes as f64 / 1024.0 * 10.0).round() / 10.0;
        if kb.fract() == 0.0 {
            format!("{kb:.0} KB")
        } else {
            format!("{kb:.1} KB")
        }
    } else {
        let mb = (bytes as f64 / 1048576.0 * 100.0).round() / 100.0;
        if mb.fract() == 0.0 {
            format!("{mb:.0} MB")
        } else if (mb * 10.0).fract() == 0.0 {
            format!("{mb:.1} MB")
        } else {
            format!("{mb:.2} MB")
        }
    }
}

pub fn get_blob_path(workspace_root: &Path, hash: &str) -> PathBuf {
    if let Ok(dir) = std::env::var("P2P_BLOB_DIR") {
        let p = PathBuf::from(dir);
        if p.is_absolute() {
            p.join(hash)
        } else {
            workspace_root.join(p).join(hash)
        }
    } else {
        workspace_root
            .join("storage/daemons/p2p/incoming")
            .join(hash)
    }
}

pub async fn list_artifacts(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let Some(pool) = state.pool().await else {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "workflow_uuid": uuid, "artifacts": [] })),
        )
            .into_response();
    };

    let wf_row: Option<sqlx::sqlite::SqliteRow> =
        sqlx::query("SELECT id FROM workspace_workflows WHERE uuid = ?")
            .bind(&uuid)
            .fetch_optional(pool.inner())
            .await
            .unwrap_or(None);

    let Some(wf_row) = wf_row else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response();
    };

    let wf_id: i64 = wf_row.try_get("id").unwrap_or(0);

    let rows: Vec<sqlx::sqlite::SqliteRow> = sqlx::query(
        "SELECT * FROM workspace_workflow_artifacts WHERE workflow_id = ? ORDER BY id DESC",
    )
    .bind(wf_id)
    .fetch_all(pool.inner())
    .await
    .unwrap_or_default();

    let artifacts: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let id: i64 = row.try_get("id").unwrap_or(0);
            let art_uuid: String = row.try_get("uuid").unwrap_or_default();
            let name: String = row.try_get("name").unwrap_or_default();
            let hash: String = row.try_get("hash").unwrap_or_default();
            let mime_type: String = row
                .try_get("mime_type")
                .unwrap_or_else(|_| "text/plain".to_string());
            let size_bytes: i64 = row.try_get("size_bytes").unwrap_or(0);
            let workflow_step_id: Option<String> = row.try_get("workflow_step_id").ok();
            let task_id: Option<i64> = row.try_get("task_id").ok();
            let creator_type: String = row
                .try_get("creator_type")
                .unwrap_or_else(|_| "agent".to_string());
            let creator_name: String = row
                .try_get("creator_name")
                .unwrap_or_else(|_| "AI Assistant".to_string());
            let metadata_raw: Option<String> = row.try_get("metadata").ok();
            let metadata: Value = metadata_raw
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or(Value::Null);
            let created_at: Option<String> = row.try_get("created_at").ok();

            let textual = is_textual(&mime_type, &name);
            let diff = is_diff(&mime_type, &name);
            let markdown = is_markdown(&mime_type, &name);
            let json_file = is_json(&mime_type, &name);
            let image = is_image(&mime_type);
            let formatted = formatted_size(size_bytes);

            json!({
                "id": id,
                "uuid": art_uuid,
                "name": name,
                "hash": hash,
                "mime_type": mime_type,
                "size_bytes": size_bytes,
                "formatted_size": formatted,
                "workflow_step_id": workflow_step_id,
                "task_id": task_id,
                "creator_type": creator_type,
                "creator_name": creator_name,
                "is_textual": textual,
                "is_diff": diff,
                "is_markdown": markdown,
                "is_json": json_file,
                "is_image": image,
                "metadata": metadata,
                "created_at": created_at,
            })
        })
        .collect();

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "workflow_uuid": uuid,
            "artifacts": artifacts,
        })),
    )
        .into_response()
}

pub async fn store_artifact(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
    Json(payload): Json<Value>,
) -> Response {
    let Some(pool) = state.pool().await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Database unavailable" })),
        )
            .into_response();
    };

    let wf_row: Option<sqlx::sqlite::SqliteRow> =
        sqlx::query("SELECT id, steps, current_step_index FROM workspace_workflows WHERE uuid = ?")
            .bind(&uuid)
            .fetch_optional(pool.inner())
            .await
            .unwrap_or(None);

    let Some(wf_row) = wf_row else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Workflow not found." })),
        )
            .into_response();
    };

    let wf_id: i64 = wf_row.try_get("id").unwrap_or(0);
    let current_step_index: i64 = wf_row.try_get("current_step_index").unwrap_or(0);
    let steps_raw: Option<String> = wf_row.try_get("steps").ok();
    let steps: Vec<Value> = steps_raw
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let current_step_id = steps
        .get(current_step_index as usize)
        .and_then(|s| s.get("step_id"))
        .and_then(Value::as_str)
        .map(|s| s.to_string());

    // Validate request
    let mut errors: HashMap<String, Vec<String>> = HashMap::new();

    let name = match payload.get("name").and_then(Value::as_str) {
        Some(s) if !s.trim().is_empty() => {
            if s.chars().count() > 255 {
                errors
                    .entry("name".to_string())
                    .or_default()
                    .push("The name field must not be greater than 255 characters.".to_string());
                ""
            } else {
                s.trim()
            }
        }
        _ => {
            errors
                .entry("name".to_string())
                .or_default()
                .push("The name field is required.".to_string());
            ""
        }
    };

    let content = match payload.get("content").and_then(Value::as_str) {
        Some(s) => s,
        _ => {
            errors
                .entry("content".to_string())
                .or_default()
                .push("The content field is required.".to_string());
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

    let mime_type = payload
        .get("mime_type")
        .and_then(Value::as_str)
        .unwrap_or_else(|| detect_mime_type(name));

    let step_id = payload
        .get("step_id")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or(current_step_id);

    let task_id: Option<i64> = payload.get("task_id").and_then(Value::as_i64);
    let creator_type = payload
        .get("creator_type")
        .and_then(Value::as_str)
        .unwrap_or("agent");
    let creator_name = payload
        .get("creator_name")
        .and_then(Value::as_str)
        .unwrap_or("AI Assistant");
    let metadata = payload.get("metadata").cloned().unwrap_or(Value::Null);
    let metadata_str = serde_json::to_string(&metadata).ok();

    // Compute hash and size
    let content_bytes = content.as_bytes();
    let hash = hex::encode(Sha256::digest(content_bytes));
    let size_bytes = content_bytes.len() as i64;
    let formatted = formatted_size(size_bytes);

    // Write blob
    let blob_path = get_blob_path(&state.workspace_root, &hash);
    if let Some(parent) = blob_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !blob_path.exists() {
        let _ = std::fs::write(&blob_path, content_bytes);
    }

    let art_uuid = Uuid::new_v4().to_string();
    let now = iso_now();

    let insert_result = sqlx::query(
        "INSERT INTO workspace_workflow_artifacts (uuid, workflow_id, workflow_step_id, task_id, name, hash, mime_type, size_bytes, creator_type, creator_name, metadata, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )
    .bind(&art_uuid)
    .bind(wf_id)
    .bind(&step_id)
    .bind(task_id)
    .bind(name)
    .bind(&hash)
    .bind(mime_type)
    .bind(size_bytes)
    .bind(creator_type)
    .bind(creator_name)
    .bind(metadata_str)
    .bind(&now)
    .bind(&now)
    .execute(pool.inner())
    .await;

    let art_id = match insert_result {
        Ok(res) => res.last_insert_rowid(),
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("Failed to create artifact: {e}") })),
            )
                .into_response();
        }
    };

    // Log activity
    let details_val = json!({ "workflow_uuid": uuid, "name": name, "size_bytes": size_bytes });
    log_activity(
        &pool,
        "artifact_attached",
        "artifact",
        Some(art_id),
        Some(&art_uuid),
        creator_type,
        creator_name,
        &format!("Artefak berkas '{name}' dilampirkan."),
        Some(&details_val),
        "info",
    )
    .await;

    (
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "artifact": {
                "id": art_id,
                "uuid": art_uuid,
                "name": name,
                "hash": hash,
                "mime_type": mime_type,
                "size_bytes": size_bytes,
                "formatted_size": formatted,
                "workflow_step_id": step_id,
                "creator_type": creator_type,
                "creator_name": creator_name,
                "created_at": now,
            }
        })),
    )
        .into_response()
}

pub async fn download_artifact(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let Some(pool) = state.pool().await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Artifact not found." })),
        )
            .into_response();
    };

    let row: Option<sqlx::sqlite::SqliteRow> = sqlx::query(
        "SELECT name, hash, mime_type FROM workspace_workflow_artifacts WHERE uuid = ?",
    )
    .bind(&uuid)
    .fetch_optional(pool.inner())
    .await
    .unwrap_or(None);

    let Some(row) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Artifact not found." })),
        )
            .into_response();
    };

    let name: String = row.try_get("name").unwrap_or_default();
    let hash: String = row.try_get("hash").unwrap_or_default();
    let mime_type: String = row
        .try_get("mime_type")
        .unwrap_or_else(|_| "application/octet-stream".to_string());

    let blob_path = get_blob_path(&state.workspace_root, &hash);
    if !blob_path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Blob file not found in local storage." })),
        )
            .into_response();
    }

    let Ok(data) = std::fs::read(&blob_path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Blob file not found in local storage." })),
        )
            .into_response();
    };

    let disposition = format!("attachment; filename=\"{name}\"");

    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, mime_type),
            (CONTENT_DISPOSITION, disposition),
        ],
        data,
    )
        .into_response()
}

pub async fn preview_artifact(
    State(state): State<AppState>,
    AxumPath(uuid): AxumPath<String>,
) -> Response {
    let Some(pool) = state.pool().await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Artifact not found." })),
        )
            .into_response();
    };

    let row: Option<sqlx::sqlite::SqliteRow> =
        sqlx::query("SELECT * FROM workspace_workflow_artifacts WHERE uuid = ?")
            .bind(&uuid)
            .fetch_optional(pool.inner())
            .await
            .unwrap_or(None);

    let Some(row) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "ok": false, "error": "Artifact not found." })),
        )
            .into_response();
    };

    let art_uuid: String = row.try_get("uuid").unwrap_or_default();
    let name: String = row.try_get("name").unwrap_or_default();
    let hash: String = row.try_get("hash").unwrap_or_default();
    let mime_type: String = row
        .try_get("mime_type")
        .unwrap_or_else(|_| "text/plain".to_string());
    let size_bytes: i64 = row.try_get("size_bytes").unwrap_or(0);
    let creator_type: String = row
        .try_get("creator_type")
        .unwrap_or_else(|_| "agent".to_string());
    let creator_name: String = row
        .try_get("creator_name")
        .unwrap_or_else(|_| "AI Assistant".to_string());
    let created_at: Option<String> = row.try_get("created_at").ok();

    let textual = is_textual(&mime_type, &name);
    let diff = is_diff(&mime_type, &name);
    let markdown = is_markdown(&mime_type, &name);
    let json_file = is_json(&mime_type, &name);
    let image = is_image(&mime_type);
    let formatted = formatted_size(size_bytes);

    let (content, truncated, total_chars) = if textual {
        let blob_path = get_blob_path(&state.workspace_root, &hash);
        if let Ok(raw_bytes) = std::fs::read(&blob_path) {
            let raw_str = String::from_utf8_lossy(&raw_bytes).to_string();
            let char_count = raw_str.chars().count();
            if char_count > 20000 {
                let truncated_content: String = raw_str.chars().take(20000).collect();
                (Some(truncated_content), true, char_count)
            } else {
                (Some(raw_str), false, char_count)
            }
        } else {
            (None, false, 0)
        }
    } else {
        (None, false, 0)
    };

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "preview": {
                "uuid": art_uuid,
                "name": name,
                "hash": hash,
                "mime_type": mime_type,
                "size_bytes": size_bytes,
                "formatted_size": formatted,
                "creator_type": creator_type,
                "creator_name": creator_name,
                "is_textual": textual,
                "is_diff": diff,
                "is_markdown": markdown,
                "is_json": json_file,
                "is_image": image,
                "content": content,
                "truncated": truncated,
                "total_chars": total_chars,
                "created_at": created_at,
            }
        })),
    )
        .into_response()
}
