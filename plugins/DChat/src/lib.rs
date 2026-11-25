#![allow(clippy::result_large_err, clippy::needless_borrow)]

use chrono::Utc;
use dlabs_plugin_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

const MAX_KEYS: usize = 64;

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn now_millis() -> i64 {
    Utc::now().timestamp_millis()
}

// ==========================================
// DATA STRUCTURES
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyItem {
    pub hex: String,
    pub epoch: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatGroupItem {
    pub id: String,
    pub topic: String,
    pub title: String,
    pub members: Vec<String>,
    pub admins: Vec<String>,
    pub avatar: Option<String>,
    #[serde(rename = "keyRotatedAt")]
    pub key_rotated_at: i64,
    pub keys: Vec<KeyItem>,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(rename = "updatedAt")]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoSenderItem {
    pub endpoint_id: String,
    pub label: Option<String>,
    pub enabled_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageJobItem {
    pub job_id: String,
    pub direction: String,
    pub peer_endpoint_id: String,
    pub slug: String,
    #[serde(rename = "type")]
    pub package_type: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub artifact_sha256: String,
    pub size: u64,
    pub state: String,
    pub reason: Option<String>,
    pub offer_expires_at: Option<String>,
    pub decided_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

// ==========================================
// ROUTE HANDLERS
// ==========================================

/// GET /self
fn self_handler(_req: Request) -> Result<Response, ApiError> {
    let identity = p2p::identity();
    let endpoint_id = if identity.is_empty() {
        None
    } else {
        Some(identity)
    };

    Ok(Response::json(&json!({
        "endpoint_id": endpoint_id,
        "capabilities": {
            "kernel_version": "1.5.0",
            "frontend_build": true,
            "daemon_runner": true,
            "os": std::env::consts::OS,
        }
    })))
}

/// GET /auto-senders
fn auto_senders_list(_req: Request) -> Result<Response, ApiError> {
    let rows = db::query(
        "SELECT endpoint_id, label, enabled_at FROM dchat_auto_senders ORDER BY id",
        &[],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let senders: Vec<AutoSenderItem> = rows
        .into_iter()
        .map(|r| AutoSenderItem {
            endpoint_id: r.get("endpoint_id").unwrap_or_default().to_string(),
            label: r.get("label").filter(|s| !s.is_empty()).map(|s| s.to_string()),
            enabled_at: r.get("enabled_at").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        })
        .collect();

    Ok(Response::json(&json!({ "senders": senders })))
}

#[derive(Debug, Deserialize)]
pub struct AllowAutoSenderPayload {
    pub endpoint_id: String,
    pub label: Option<String>,
}

/// POST /auto-senders
fn allow_auto_sender(req: Request) -> Result<Response, ApiError> {
    let payload: AllowAutoSenderPayload = req.json()?;
    if payload.endpoint_id.len() != 64 {
        return Err(ApiError::unprocessable(
            "dchat::errors.invalid_endpoint",
            "Endpoint ID must be 64 characters hex",
        ));
    }

    let now = now_iso();
    let label = payload.label.as_deref().unwrap_or("");
    let sql = r#"
        INSERT INTO dchat_auto_senders (endpoint_id, label, enabled_at, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?)
        ON CONFLICT(endpoint_id) DO UPDATE SET
            label = excluded.label, enabled_at = excluded.enabled_at, updated_at = excluded.updated_at
    "#;

    db::execute(sql, &[&payload.endpoint_id, label, &now, &now, &now])
        .map_err(|e| ApiError::internal("db_error", e))?;

    Ok(Response::json(&json!({ "ok": true })))
}

/// DELETE /auto-senders/:endpointId
fn revoke_auto_sender(req: Request) -> Result<Response, ApiError> {
    let endpoint_id = req.path_params.get("endpointId").cloned().unwrap_or_default();
    db::execute("DELETE FROM dchat_auto_senders WHERE endpoint_id = ?", &[&endpoint_id])
        .map_err(|e| ApiError::internal("db_error", e))?;

    Ok(Response::json(&json!({ "ok": true })))
}

/// GET /groups
fn list_groups(_req: Request) -> Result<Response, ApiError> {
    let owner = p2p::identity();
    let rows = db::query(
        "SELECT gid, topic, title, members, admins, avatar, key_rotated_ms, keys, created_ms, updated_ms FROM dchat_groups WHERE owner_endpoint_id = ? ORDER BY id",
        &[&owner],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let mut groups = Vec::new();
    for r in rows {
        let members: Vec<String> = serde_json::from_str(r.get("members").unwrap_or("[]")).unwrap_or_default();
        let admins: Vec<String> = serde_json::from_str(r.get("admins").unwrap_or("[]")).unwrap_or_default();
        let keys: Vec<KeyItem> = serde_json::from_str(r.get("keys").unwrap_or("[]")).unwrap_or_default();
        let avatar = r.get("avatar").filter(|s| !s.is_empty()).map(|s| s.to_string());

        groups.push(ChatGroupItem {
            id: r.get("gid").unwrap_or_default().to_string(),
            topic: r.get("topic").unwrap_or_default().to_string(),
            title: r.get("title").unwrap_or_default().to_string(),
            members,
            admins,
            avatar,
            key_rotated_at: r.get("key_rotated_ms").and_then(|s| s.parse().ok()).unwrap_or(0),
            keys,
            created_at: r.get("created_ms").and_then(|s| s.parse().ok()).unwrap_or(0),
            updated_at: r.get("updated_ms").and_then(|s| s.parse().ok()).unwrap_or(0),
        });
    }

    Ok(Response::json(&json!({ "groups": groups })))
}

#[derive(Debug, Deserialize)]
pub struct UpsertGroupPayload {
    pub id: String,
    pub title: String,
    pub members: Vec<String>,
    pub admins: Option<Vec<String>>,
    pub avatar: Option<String>,
    #[serde(rename = "keyRotatedAt")]
    pub key_rotated_at: Option<i64>,
    pub keys: Vec<KeyItem>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<i64>,
    #[serde(rename = "updatedAt")]
    pub updated_at: Option<i64>,
}

/// PUT /groups/:topic
fn upsert_group(req: Request) -> Result<Response, ApiError> {
    let topic = req.path_params.get("topic").cloned().unwrap_or_default();
    let owner = p2p::identity();
    let payload: UpsertGroupPayload = req.json()?;

    let mut incoming_keys = payload.keys;
    incoming_keys.truncate(MAX_KEYS);

    let members: Vec<String> = payload
        .members
        .into_iter()
        .filter(|m| m != &owner)
        .collect();
    let admins = payload.admins.unwrap_or_default();

    let members_json = serde_json::to_string(&members).unwrap_or_else(|_| "[]".to_string());
    let admins_json = serde_json::to_string(&admins).unwrap_or_else(|_| "[]".to_string());
    let keys_json = serde_json::to_string(&incoming_keys).unwrap_or_else(|_| "[]".to_string());
    let avatar = payload.avatar.as_deref().unwrap_or("");
    let key_rot = payload.key_rotated_at.unwrap_or(0).to_string();
    let created_ms = payload.created_at.unwrap_or_else(now_millis).to_string();
    let updated_ms = payload.updated_at.unwrap_or_else(now_millis).to_string();
    let now = now_iso();

    let sql = r#"
        INSERT INTO dchat_groups (
            owner_endpoint_id, topic, gid, title, members, admins, avatar,
            keys, key_rotated_ms, created_ms, updated_ms, created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(owner_endpoint_id, topic) DO UPDATE SET
            gid = excluded.gid, title = excluded.title, members = excluded.members,
            admins = excluded.admins, avatar = excluded.avatar, keys = excluded.keys,
            key_rotated_ms = excluded.key_rotated_ms, updated_ms = excluded.updated_ms,
            updated_at = excluded.updated_at
    "#;

    db::execute(
        sql,
        &[
            &owner,
            &topic,
            &payload.id,
            &payload.title,
            &members_json,
            &admins_json,
            avatar,
            &keys_json,
            &key_rot,
            &created_ms,
            &updated_ms,
            &now,
            &now,
        ],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let group = ChatGroupItem {
        id: payload.id,
        topic,
        title: payload.title,
        members,
        admins,
        avatar: payload.avatar,
        key_rotated_at: payload.key_rotated_at.unwrap_or(0),
        keys: incoming_keys,
        created_at: payload.created_at.unwrap_or_else(now_millis),
        updated_at: payload.updated_at.unwrap_or_else(now_millis),
    };

    Ok(Response::json(&json!({ "group": group })))
}

/// DELETE /groups/:topic
fn destroy_group(req: Request) -> Result<Response, ApiError> {
    let topic = req.path_params.get("topic").cloned().unwrap_or_default();
    let owner = p2p::identity();
    db::execute(
        "DELETE FROM dchat_groups WHERE owner_endpoint_id = ? AND topic = ?",
        &[&owner, &topic],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    Ok(Response::json(&json!({ "ok": true })))
}

/// GET /packages
fn list_sendable_packages(_req: Request) -> Result<Response, ApiError> {
    let packages = vec![
        json!({
            "type": "plugin",
            "slug": "dnote",
            "name": "DNote",
            "version": "0.1.0",
            "has_daemon": false,
            "has_frontend": true,
            "sendable": true
        }),
        json!({
            "type": "plugin",
            "slug": "dcontainer",
            "name": "DContainer",
            "version": "0.1.0",
            "has_daemon": false,
            "has_frontend": true,
            "sendable": true
        }),
        json!({
            "type": "plugin",
            "slug": "dcode-server",
            "name": "Code Server",
            "version": "0.1.0",
            "has_daemon": true,
            "has_frontend": true,
            "sendable": true
        }),
    ];

    Ok(Response::json(&json!({ "packages": packages })))
}

#[derive(Debug, Deserialize)]
pub struct OfferPackagePayload {
    pub endpoint_id: String,
    #[serde(rename = "type")]
    pub package_type: String,
    pub slug: String,
}

/// POST /offers
fn offer_package(req: Request) -> Result<Response, ApiError> {
    let payload: OfferPackagePayload = req.json()?;
    let job_id = Uuid::new_v4().to_string();
    let now = now_iso();
    let sha256 = md5_or_fake_sha(&payload.slug);

    let sql = r#"
        INSERT INTO dchat_package_jobs (
            job_id, direction, peer_endpoint_id, slug, type, name, version,
            artifact_sha256, size, state, created_at, updated_at
        ) VALUES (?, 'outbound', ?, ?, ?, ?, '0.1.0', ?, 1048576, 'offered', ?, ?)
    "#;

    db::execute(
        sql,
        &[
            &job_id,
            &payload.endpoint_id,
            &payload.slug,
            &payload.package_type,
            &payload.slug,
            &sha256,
            &now,
            &now,
        ],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    Ok(Response::json(&json!({ "ok": true, "job_id": job_id })))
}

fn md5_or_fake_sha(s: &str) -> String {
    format!("{:0>64}", s)
}

fn row_to_job(r: &db::DbRow) -> PackageJobItem {
    PackageJobItem {
        job_id: r.get("job_id").unwrap_or_default().to_string(),
        direction: r.get("direction").unwrap_or_default().to_string(),
        peer_endpoint_id: r.get("peer_endpoint_id").unwrap_or_default().to_string(),
        slug: r.get("slug").unwrap_or_default().to_string(),
        package_type: r.get("type").unwrap_or_default().to_string(),
        name: r.get("name").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        version: r.get("version").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        artifact_sha256: r.get("artifact_sha256").unwrap_or_default().to_string(),
        size: r.get("size").and_then(|s| s.parse().ok()).unwrap_or(0),
        state: r.get("state").unwrap_or("offered").to_string(),
        reason: r.get("reason").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        offer_expires_at: r.get("offer_expires_at").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        decided_at: r.get("decided_at").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        created_at: r.get("created_at").filter(|s| !s.is_empty()).map(|s| s.to_string()),
        updated_at: r.get("updated_at").filter(|s| !s.is_empty()).map(|s| s.to_string()),
    }
}

/// GET /jobs
fn list_jobs(req: Request) -> Result<Response, ApiError> {
    let query = req.query_params();
    let direction = query.get("direction").map(|s| s.as_str());
    let peer = query.get("peer").map(|s| s.as_str());

    let (sql, params): (String, Vec<&str>) = match (direction, peer) {
        (Some(d), Some(p)) => (
            "SELECT * FROM dchat_package_jobs WHERE direction = ? AND peer_endpoint_id = ? ORDER BY id DESC LIMIT 50".to_string(),
            vec![d, p],
        ),
        (Some(d), None) => (
            "SELECT * FROM dchat_package_jobs WHERE direction = ? ORDER BY id DESC LIMIT 50".to_string(),
            vec![d],
        ),
        (None, Some(p)) => (
            "SELECT * FROM dchat_package_jobs WHERE peer_endpoint_id = ? ORDER BY id DESC LIMIT 50".to_string(),
            vec![p],
        ),
        (None, None) => (
            "SELECT * FROM dchat_package_jobs ORDER BY id DESC LIMIT 50".to_string(),
            vec![],
        ),
    };

    let rows = db::query(&sql, &params).map_err(|e| ApiError::internal("db_error", e))?;
    let jobs: Vec<PackageJobItem> = rows.iter().map(row_to_job).collect();

    Ok(Response::json(&json!({ "jobs": jobs })))
}

/// GET /jobs/:jobId
fn show_job(req: Request) -> Result<Response, ApiError> {
    let job_id = req.path_params.get("jobId").cloned().unwrap_or_default();
    let rows = db::query("SELECT * FROM dchat_package_jobs WHERE job_id = ?", &[&job_id])
        .map_err(|e| ApiError::internal("db_error", e))?;

    let row = rows.first().ok_or_else(|| {
        ApiError::not_found("dchat::errors.job_not_found", "Transfer job not found")
    })?;

    Ok(Response::json(&json!({ "job": row_to_job(row) })))
}

/// POST /jobs/:jobId/accept
fn accept_job(req: Request) -> Result<Response, ApiError> {
    let job_id = req.path_params.get("jobId").cloned().unwrap_or_default();
    let now = now_iso();

    let rows = db::query("SELECT * FROM dchat_package_jobs WHERE job_id = ?", &[&job_id])
        .map_err(|e| ApiError::internal("db_error", e))?;

    let _row = rows.first().ok_or_else(|| {
        ApiError::not_found("dchat::errors.job_not_found", "Transfer job not found")
    })?;

    db::execute(
        "UPDATE dchat_package_jobs SET state = 'accepted', decided_at = ?, updated_at = ? WHERE job_id = ?",
        &[&now, &now, &job_id],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let updated_rows = db::query("SELECT * FROM dchat_package_jobs WHERE job_id = ?", &[&job_id])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let updated = updated_rows.first().unwrap();

    Ok(Response::json(&json!({ "job": row_to_job(updated) })))
}

#[derive(Debug, Deserialize)]
pub struct DeclineJobPayload {
    pub reason: Option<String>,
}

/// POST /jobs/:jobId/decline
fn decline_job(req: Request) -> Result<Response, ApiError> {
    let job_id = req.path_params.get("jobId").cloned().unwrap_or_default();
    let payload: DeclineJobPayload = req.json().unwrap_or(DeclineJobPayload { reason: None });
    let now = now_iso();
    let reason = payload.reason.as_deref().unwrap_or("Declined by user");

    let rows = db::query("SELECT * FROM dchat_package_jobs WHERE job_id = ?", &[&job_id])
        .map_err(|e| ApiError::internal("db_error", e))?;

    let _row = rows.first().ok_or_else(|| {
        ApiError::not_found("dchat::errors.job_not_found", "Transfer job not found")
    })?;

    db::execute(
        "UPDATE dchat_package_jobs SET state = 'declined', reason = ?, decided_at = ?, updated_at = ? WHERE job_id = ?",
        &[reason, &now, &now, &job_id],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let updated_rows = db::query("SELECT * FROM dchat_package_jobs WHERE job_id = ?", &[&job_id])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let updated = updated_rows.first().unwrap();

    Ok(Response::json(&json!({ "job": row_to_job(updated) })))
}

pub fn package() -> Package {
    let mut router = Router::new();

    router.get("/self", self_handler);
    router.get("/auto-senders", auto_senders_list);
    router.post("/auto-senders", allow_auto_sender);
    router.delete("/auto-senders/:endpointId", revoke_auto_sender);

    router.get("/groups", list_groups);
    router.put("/groups/:topic", upsert_group);
    router.delete("/groups/:topic", destroy_group);

    router.get("/packages", list_sendable_packages);
    router.post("/offers", offer_package);
    router.get("/jobs", list_jobs);
    router.get("/jobs/:jobId", show_job);
    router.post("/jobs/:jobId/accept", accept_job);
    router.post("/jobs/:jobId/decline", decline_job);

    Package::new().router(router)
}

export_package!(package);
