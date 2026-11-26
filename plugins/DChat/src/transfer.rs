//! Package transfer between nodes (PHP `PackageTransferController`, `PackageOffer`, `PackagePush`,
//! `PackageTransferListener`, `InstallPushedPackageJob`, `PushedBlobs`).

use chrono::Duration;
use dlabs_plugin_sdk::prelude::*;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::io::Read;

use crate::env::{Env, Installed, Row, db_time, int, iso, opt};
use crate::groups::{auto_sender_allows, db_err};
use crate::i18n;
use crate::validate::{self as v, Errors};

pub const APP: &str = "dchat";
pub const LEGACY_APP: &str = "dnode";
pub const TYPE_INSTALL_REQUEST: &str = "install-request";
pub const TYPE_INSTALL_ACCEPT: &str = "install-accept";
pub const TYPE_INSTALL_DECLINE: &str = "install-decline";
pub const TYPE_INSTALL_READY: &str = "install-ready";
pub const TYPE_INSTALL_RESULT: &str = "install-result";

pub const OUTBOUND: &str = "outbound";
pub const INBOUND: &str = "inbound";
pub const OFFERED: &str = "offered";
pub const ACCEPTED: &str = "accepted";
pub const SENT: &str = "sent";
pub const INSTALLING: &str = "installing";
pub const DONE: &str = "done";
pub const FAILED: &str = "failed";
pub const DECLINED: &str = "declined";
pub const EXPIRED: &str = "expired";

pub const OFFER_TTL_DAYS: i64 = 7;
pub const MAX_PENDING_PER_SENDER: i64 = 3;
pub const MAX_PENDING_TOTAL: i64 = 20;
/// Kernel blob ceiling; blob transfer has no resume.
pub const MAX_ARTIFACT_BYTES: usize = 64 * 1024 * 1024;
pub const OFFERS_DIR: &str = "offers";

/// Error carrying a translation key (`DChatException`).
#[derive(Debug)]
pub enum Failure {
    Keyed(String, Map<String, Value>),
    Other(String),
}

impl Failure {
    fn key(key: &str) -> Self {
        Failure::Keyed(key.to_string(), Map::new())
    }

    pub fn message(&self, locale: &str) -> String {
        match self {
            Failure::Keyed(k, p) => i18n::trans(locale, k, p),
            Failure::Other(m) => m.clone(),
        }
    }
}

impl From<String> for Failure {
    fn from(e: String) -> Self {
        Failure::Other(e)
    }
}

fn api_message(locale: &str, key: &str, params: &Map<String, Value>, status: u16) -> Response {
    let params_v = if params.is_empty() { json!([]) } else { Value::Object(params.clone()) };
    Response::status_json(status, &json!({ "message": i18n::trans(locale, key, params), "key": key, "params": params_v }))
}

// ---------- jobs table ----------

#[derive(Debug, Clone)]
pub struct Job {
    pub job_id: String,
    pub direction: String,
    pub peer: String,
    pub slug: String,
    pub kind: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub sha256: String,
    pub artifact_path: Option<String>,
    pub size: i64,
    pub state: String,
    pub reason: Option<String>,
    pub offer_expires_at: Option<String>,
    pub updated_at: Option<String>,
}

impl Job {
    fn from_row(r: &Row) -> Self {
        Job {
            job_id: opt(r, "job_id").unwrap_or_default(),
            direction: opt(r, "direction").unwrap_or_default(),
            peer: opt(r, "peer_endpoint_id").unwrap_or_default(),
            slug: opt(r, "slug").unwrap_or_default(),
            kind: opt(r, "type").unwrap_or_default(),
            name: opt(r, "name"),
            version: opt(r, "version"),
            sha256: opt(r, "artifact_sha256").unwrap_or_default(),
            artifact_path: opt(r, "artifact_path"),
            size: int(r, "size"),
            state: opt(r, "state").unwrap_or_default(),
            reason: opt(r, "reason"),
            offer_expires_at: opt(r, "offer_expires_at"),
            updated_at: opt(r, "updated_at"),
        }
    }

    pub fn is_settled(&self) -> bool {
        [DONE, FAILED, DECLINED, EXPIRED].contains(&self.state.as_str())
    }

    fn is_offer_expired(&self, env: &dyn Env) -> bool {
        self.state == OFFERED && self.offer_expires_at.as_deref().is_some_and(|t| t < db_time(env.now()).as_str())
    }
}

const JOB_COLUMNS: &str = "job_id, direction, peer_endpoint_id, slug, type, name, version, artifact_sha256, artifact_path, size, state, reason, offer_expires_at, updated_at";

pub fn find_job(env: &dyn Env, job_id: &str) -> Result<Option<Job>, String> {
    Ok(env
        .query(&format!("SELECT {JOB_COLUMNS} FROM dchat_package_jobs WHERE job_id = ? LIMIT 1"), &[job_id])?
        .first()
        .map(Job::from_row))
}

/// `forceFill([...])->save()`: writes the given columns and bumps `updated_at`.
fn update_job(env: &dyn Env, job: &mut Job, cols: &[(&str, Option<&str>)]) -> Result<(), String> {
    let now = db_time(env.now());
    let mut sets: Vec<String> = cols.iter().map(|(c, _)| format!("{c} = NULLIF(?, '')")).collect();
    sets.push("updated_at = ?".into());
    let mut params: Vec<&str> = cols.iter().map(|(_, v)| v.unwrap_or("")).collect();
    params.push(&now);
    params.push(&job.job_id);
    env.execute(&format!("UPDATE dchat_package_jobs SET {} WHERE job_id = ?", sets.join(", ")), &params)?;
    *job = find_job(env, &job.job_id)?.ok_or("job vanished")?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn insert_job(env: &dyn Env, job_id: &str, direction: &str, peer: &str, slug: &str, kind: &str, name: Option<&str>, version: Option<&str>, sha256: &str, path: Option<&str>, size: i64) -> Result<Job, String> {
    let now = env.now();
    let expires = db_time(now + Duration::days(OFFER_TTL_DAYS));
    let now_s = db_time(now);
    let size_s = size.to_string();
    env.execute(
        "INSERT INTO dchat_package_jobs (job_id, direction, peer_endpoint_id, slug, type, name, version, artifact_sha256, artifact_path, size, state, offer_expires_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, NULLIF(?, ''), NULLIF(?, ''), ?, NULLIF(?, ''), ?, ?, ?, ?, ?)",
        &[job_id, direction, peer, slug, kind, name.unwrap_or(""), version.unwrap_or(""), sha256, path.unwrap_or(""), &size_s, OFFERED, &expires, &now_s, &now_s],
    )?;
    find_job(env, job_id)?.ok_or_else(|| "job insert failed".to_string())
}

fn find_installed<'a>(all: &'a [Installed], kind: &str, slug: &str) -> Option<&'a Installed> {
    all.iter().find(|i| i.kind == kind && i.slug == slug)
}

fn installed(env: &dyn Env) -> Result<Vec<Installed>, String> {
    env.installed_packages()
}

fn present(job: &Job, installed: &[Installed]) -> Value {
    let inst = find_installed(installed, &job.kind, &job.slug);
    json!({
        "job_id": job.job_id,
        "direction": job.direction,
        "peer_endpoint_id": job.peer,
        "type": job.kind,
        "slug": job.slug,
        "name": job.name,
        "version": job.version,
        "size": job.size,
        "state": job.state,
        "reason": job.reason,
        "installed_version": inst.and_then(|i| i.version.clone()),
        "installed_protected": inst.is_some_and(|i| i.protected),
        "offer_expires_at": iso(job.offer_expires_at.clone()),
        "updated_at": iso(job.updated_at.clone()),
    })
}

// ---------- HTTP ----------

pub fn packages(env: &dyn Env) -> Result<Response, ApiError> {
    let items: Vec<Value> = installed(env)
        .map_err(|e| ApiError::internal("packages_unavailable", e))?
        .iter()
        .map(|i| {
            json!({
                "type": i.kind,
                "slug": i.slug,
                "name": i.name,
                "version": i.version,
                "has_daemon": i.has_daemon,
                "has_frontend": i.has_frontend,
                // Built-in OS packages are rejected by the receiver, so offering them would promise a certain failure.
                "sendable": !i.protected,
            })
        })
        .collect();
    Ok(Response::json(&json!({ "packages": items })))
}

pub fn offer_http(env: &dyn Env, locale: &str, body: &[u8]) -> Response {
    let data = v::input(body);
    let mut e = Errors::default();
    let mut endpoint = String::new();
    if v::required(&mut e, &data, "endpoint_id")
        && let Some(s) = v::string(&mut e, "endpoint_id", &data["endpoint_id"])
    {
        v::size_chars(&mut e, "endpoint_id", s, 64);
        if !v::is_hex64(s) {
            v::regex_fail(&mut e, "endpoint_id");
        }
        endpoint = s.to_string();
    }
    let mut kind = String::new();
    if v::required(&mut e, &data, "type") {
        match data["type"].as_str() {
            Some(t @ ("plugin" | "widget")) => kind = t.to_string(),
            _ => e.add("type", "The selected type is invalid.".into()),
        }
    }
    let mut slug = String::new();
    if v::required(&mut e, &data, "slug")
        && let Some(s) = v::string(&mut e, "slug", &data["slug"])
    {
        v::max_chars(&mut e, "slug", s, 120);
        slug = s.to_string();
    }
    if !e.is_empty() {
        return e.into_response();
    }
    match offer(env, &endpoint, &kind, &slug) {
        Ok(job) => Response::json(&json!({ "ok": true, "job_id": job.job_id })),
        Err(Failure::Keyed(k, p)) => api_message(locale, &k, &p, 422),
        Err(Failure::Other(m)) => {
            let mut p = Map::new();
            p.insert("error".into(), json!(m));
            api_message(locale, "dchat::errors.push_failed", &p, 502)
        }
    }
}

pub fn jobs(env: &dyn Env, query: &std::collections::HashMap<String, String>) -> Result<Response, ApiError> {
    let mut sql = format!("SELECT {JOB_COLUMNS} FROM dchat_package_jobs WHERE 1 = 1");
    let mut params: Vec<&str> = Vec::new();
    if let Some(d) = query.get("direction").filter(|d| !d.is_empty()) {
        sql.push_str(" AND direction = ?");
        params.push(d);
    }
    if let Some(p) = query.get("peer").filter(|p| !p.is_empty()) {
        sql.push_str(" AND peer_endpoint_id = ?");
        params.push(p);
    }
    sql.push_str(" ORDER BY id DESC LIMIT 50");
    let rows = env.query(&sql, &params).map_err(db_err)?;
    let installed = installed(env).map_err(db_err)?;
    let list: Vec<Value> = rows.iter().map(|r| present(&Job::from_row(r), &installed)).collect();
    Ok(Response::json(&json!({ "jobs": list })))
}

pub fn job_show(env: &dyn Env, locale: &str, job_id: &str) -> Result<Response, ApiError> {
    expire_stale(env).map_err(db_err)?;
    match find_job(env, job_id).map_err(db_err)? {
        None => Ok(api_message(locale, "dchat::errors.job_not_found", &Map::new(), 404)),
        Some(job) => Ok(Response::json(&json!({ "job": present(&job, &installed(env).map_err(db_err)?) }))),
    }
}

pub fn accept_http(env: &dyn Env, locale: &str, job_id: &str) -> Result<Response, ApiError> {
    decide(env, locale, job_id, |job| accept(env, job))
}

pub fn decline_http(env: &dyn Env, locale: &str, job_id: &str, body: &[u8]) -> Result<Response, ApiError> {
    let data = v::input(body);
    let mut e = Errors::default();
    let mut reason = None;
    if let Some(r) = data.get("reason").filter(|r| !r.is_null())
        && let Some(s) = v::string(&mut e, "reason", r)
    {
        v::max_chars(&mut e, "reason", s, 200);
        reason = Some(s.to_string());
    }
    if !e.is_empty() {
        return Ok(e.into_response());
    }
    decide(env, locale, job_id, |job| decline(env, job, reason.as_deref(), locale))
}

fn decide(env: &dyn Env, locale: &str, job_id: &str, action: impl FnOnce(&mut Job) -> Result<(), Failure>) -> Result<Response, ApiError> {
    let Some(mut job) = find_job(env, job_id).map_err(db_err)?.filter(|j| j.direction == INBOUND) else {
        return Ok(api_message(locale, "dchat::errors.job_not_found", &Map::new(), 404));
    };
    match action(&mut job) {
        Ok(()) => {}
        Err(Failure::Keyed(k, p)) => return Ok(api_message(locale, &k, &p, 422)),
        Err(Failure::Other(m)) => {
            let mut p = Map::new();
            p.insert("error".into(), json!(m));
            return Ok(api_message(locale, "dchat::errors.decide_failed", &p, 502));
        }
    }
    let job = find_job(env, job_id).map_err(db_err)?.ok_or_else(|| db_err("job vanished".into()))?;
    Ok(Response::json(&json!({ "job": present(&job, &installed(env).map_err(db_err)?) })))
}

// ---------- receiving side (PackageOffer) ----------

fn user_locale(env: &dyn Env) -> String {
    let raw = env.locale();
    if raw.trim().to_ascii_lowercase().starts_with("id") { "id".into() } else { "en".into() }
}

pub fn expire_stale(env: &dyn Env) -> Result<(), String> {
    let now = db_time(env.now());
    let locale = user_locale(env);
    let reason = i18n::t(&locale, "dchat::errors.offer_expired");
    env.execute(
        "UPDATE dchat_package_jobs SET state = ?, reason = ?, updated_at = ? WHERE state = ? AND offer_expires_at IS NOT NULL AND offer_expires_at <> '' AND offer_expires_at < ?",
        &[EXPIRED, &reason, &now, OFFERED, &now],
    )?;
    Ok(())
}

fn assert_decidable(env: &dyn Env, job: &mut Job) -> Result<(), Failure> {
    if job.is_offer_expired(env) {
        let locale = user_locale(env);
        let reason = i18n::t(&locale, "dchat::errors.offer_expired");
        update_job(env, job, &[("state", Some(EXPIRED)), ("reason", Some(&reason))])?;
        return Err(Failure::key("dchat::errors.offer_expired"));
    }
    if job.state != OFFERED {
        return Err(Failure::key("dchat::errors.offer_not_pending"));
    }
    Ok(())
}

fn reply(env: &dyn Env, peer: &str, job_id: &str, msg_type: &str, id: &str, reason: Option<&str>) -> Result<(), String> {
    let mut body = Map::new();
    body.insert("job_id".into(), json!(job_id));
    if let Some(r) = reason {
        body.insert("reason".into(), json!(r));
    }
    env.mailbox_send(peer, APP, msg_type, id, &Value::Object(body))
}

pub fn accept(env: &dyn Env, job: &mut Job) -> Result<(), Failure> {
    assert_decidable(env, job)?;
    let now = db_time(env.now());
    update_job(env, job, &[("state", Some(ACCEPTED)), ("decided_at", Some(&now))])?;
    reply(env, &job.peer, &job.job_id, TYPE_INSTALL_ACCEPT, &format!("install-accept:{}", job.job_id), None)?;
    Ok(())
}

pub fn decline(env: &dyn Env, job: &mut Job, reason: Option<&str>, locale: &str) -> Result<(), Failure> {
    assert_decidable(env, job)?;
    let now = db_time(env.now());
    update_job(env, job, &[("state", Some(DECLINED)), ("reason", reason), ("decided_at", Some(&now))])?;
    let sent = reason.map(str::to_string).unwrap_or_else(|| i18n::t(locale, "dchat::errors.declined_by_user"));
    reply(env, &job.peer, &job.job_id, TYPE_INSTALL_DECLINE, &format!("install-decline:{}", job.job_id), Some(&sent))?;
    Ok(())
}

fn count(env: &dyn Env, sql: &str, params: &[&str]) -> Result<i64, String> {
    Ok(env.query(sql, params)?.first().map(|r| int(r, "n")).unwrap_or(0))
}

/// A "full" refusal is replied, not dropped, or the sender hangs in `offered` forever.
fn capacity_refusal(env: &dyn Env, sender: &str) -> Result<Option<String>, String> {
    let base = "SELECT COUNT(*) AS n FROM dchat_package_jobs WHERE direction = 'inbound' AND state = 'offered'";
    let locale = user_locale(env);
    if count(env, &format!("{base} AND peer_endpoint_id = ?"), &[sender])? >= MAX_PENDING_PER_SENDER {
        let mut p = Map::new();
        p.insert("max".into(), json!(MAX_PENDING_PER_SENDER));
        return Ok(Some(i18n::trans(&locale, "dchat::errors.too_many_offers_from_sender", &p)));
    }
    if count(env, base, &[])? >= MAX_PENDING_TOTAL {
        let mut p = Map::new();
        p.insert("max".into(), json!(MAX_PENDING_TOTAL));
        return Ok(Some(i18n::trans(&locale, "dchat::errors.too_many_offers_total", &p)));
    }
    Ok(None)
}

fn body_str(body: &Map<String, Value>, key: &str) -> Option<String> {
    match body.get(key)? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// `$sender` comes from the kernel-verified envelope; payload values are never trusted for identity.
pub fn record(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<Option<Job>, Failure> {
    let job_id = body_str(body, "job_id").unwrap_or_default();
    let sha = body_str(body, "sha256").unwrap_or_default();
    if job_id.is_empty() || !v::is_hex64(&sha) {
        return Ok(None);
    }
    if let Some(existing) = find_job(env, &job_id)? {
        return Ok(Some(existing));
    }
    expire_stale(env)?;
    if let Some(refusal) = capacity_refusal(env, sender)? {
        reply(env, sender, &job_id, TYPE_INSTALL_DECLINE, &format!("install-decline:{job_id}"), Some(&refusal))?;
        return Ok(None);
    }
    let kind = if body.get("type").and_then(Value::as_str) == Some("widget") { "widget" } else { "plugin" };
    let size = match body.get("size") {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    };
    let mut job = insert_job(
        env,
        &job_id,
        INBOUND,
        sender,
        &body_str(body, "slug").unwrap_or_default(),
        kind,
        body_str(body, "name").as_deref(),
        body_str(body, "version").as_deref(),
        &sha,
        None,
        size,
    )?;
    if auto_sender_allows(env, sender) {
        accept(env, &mut job)?;
    }
    Ok(Some(job))
}

// ---------- sending side (PackagePush) ----------

/// PHP `number_format($x, 1)`.
fn number_format_1(x: f64) -> String {
    let s = format!("{x:.1}");
    let (int_part, frac) = s.split_once('.').unwrap_or((&s, "0"));
    let mut grouped = String::new();
    for (i, c) in int_part.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            grouped.insert(0, ',');
        }
        grouped.insert(0, c);
    }
    format!("{grouped}.{frac}")
}

pub fn offer(env: &dyn Env, endpoint: &str, kind: &str, slug: &str) -> Result<Job, Failure> {
    let installed = installed(env)?;
    let Some(item) = find_installed(&installed, kind, slug) else {
        let mut p = Map::new();
        p.insert("type".into(), json!(kind));
        p.insert("slug".into(), json!(slug));
        return Err(Failure::Keyed("dchat::errors.package_not_installed".into(), p));
    };
    if item.protected {
        return Err(Failure::key("dchat::errors.protected_package"));
    }
    let zip = env.export_package(&item.kind, &item.slug)?;
    if zip.len() > MAX_ARTIFACT_BYTES {
        let mut p = Map::new();
        p.insert("size".into(), json!(number_format_1(zip.len() as f64 / 1_048_576.0)));
        return Err(Failure::Keyed("dchat::errors.artifact_too_large".into(), p));
    }
    let path = format!("{OFFERS_DIR}/{}-{}-{}.zip", item.kind, item.slug, env.random_hex(4));
    env.file_write(&path, &zip).map_err(|_| {
        let mut p = Map::new();
        p.insert("dir".into(), json!(OFFERS_DIR));
        Failure::Keyed("dchat::errors.export_dir_failed".into(), p)
    })?;
    let sha = hex::encode(Sha256::digest(&zip));
    let job_id = env.ulid();
    let size = zip.len() as i64;
    let mut job = insert_job(env, &job_id, OUTBOUND, endpoint, &item.slug, &item.kind, Some(&item.name), item.version.as_deref(), &sha, Some(&path), size)?;
    let body = json!({
        "job_id": job_id,
        "slug": item.slug,
        "type": item.kind,
        "name": item.name,
        "version": item.version,
        "sha256": sha,
        "size": size,
        "has_daemon": item.has_daemon,
    });
    if let Err(e) = env.mailbox_send(endpoint, APP, TYPE_INSTALL_REQUEST, &format!("install:{job_id}"), &body) {
        settle(env, &mut job, FAILED, Some(&e))?;
        return Err(Failure::Other(e));
    }
    Ok(job)
}

/// Receiver pressed Install: push the bytes, then signal they may be pulled. Pin here, not at offer time.
pub fn deliver(env: &dyn Env, job: &mut Job) -> Result<(), Failure> {
    let locale = user_locale(env);
    let bytes = match job.artifact_path.as_deref().map(|p| env.file_read(p)) {
        Some(Ok(b)) => b,
        _ => {
            let reason = i18n::t(&locale, "dchat::errors.artifact_gone");
            settle(env, job, FAILED, Some(&reason))?;
            return Ok(());
        }
    };
    let blob_id = match env.blob_send(&job.peer, &bytes, "application/zip") {
        Ok(id) => id,
        Err(e) => {
            settle(env, job, FAILED, Some(&e))?;
            return Err(Failure::Other(e));
        }
    };
    if !blob_id.is_empty() && blob_id != job.sha256 {
        let reason = i18n::t(&locale, "dchat::errors.blob_id_mismatch_short");
        let expected = job.sha256.clone();
        settle(env, job, FAILED, Some(&reason))?;
        let mut p = Map::new();
        p.insert("actual".into(), json!(blob_id));
        p.insert("expected".into(), json!(expected));
        return Err(Failure::Keyed("dchat::errors.blob_id_mismatch".into(), p));
    }
    env.blob_pin(&job.sha256, true)?;
    update_job(env, job, &[("state", Some(SENT))])?;
    env.mailbox_send(
        &job.peer,
        APP,
        TYPE_INSTALL_READY,
        &format!("install-ready:{}", job.job_id),
        &json!({ "job_id": job.job_id, "sha256": job.sha256 }),
    )?;
    Ok(())
}

/// Offer that fell through: the artifact is deleted now, not left to a sweeper.
pub fn settle(env: &dyn Env, job: &mut Job, state: &str, reason: Option<&str>) -> Result<(), String> {
    if let Some(p) = job.artifact_path.as_deref() {
        env.file_delete(p);
    }
    let now = db_time(env.now());
    update_job(env, job, &[("state", Some(state)), ("reason", reason), ("artifact_path", None), ("decided_at", Some(&now))])
}

// ---------- mailbox listener (PackageTransferListener) ----------

fn decode(raw: Option<&Value>) -> Map<String, Value> {
    match raw {
        Some(Value::Object(o)) => o.clone(),
        Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
            Ok(Value::Object(o)) => o,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

pub fn on_frame(env: &dyn Env, frame: &Value) {
    let app = frame.get("app").and_then(Value::as_str).unwrap_or("");
    if frame.get("type").and_then(Value::as_str) != Some("mailbox") || (app != APP && app != LEGACY_APP) {
        return;
    }
    let sender = frame.get("sender").and_then(Value::as_str).unwrap_or("");
    let msg_type = frame.get("msg_type").and_then(Value::as_str).unwrap_or("");
    let body = decode(frame.get("payload"));
    if sender.is_empty() {
        return;
    }
    if app == LEGACY_APP {
        reject_legacy(env, sender, msg_type, &body);
        return;
    }
    let result: Result<(), Failure> = match msg_type {
        TYPE_INSTALL_REQUEST => record(env, sender, &body).map(|_| ()),
        TYPE_INSTALL_ACCEPT => on_accept(env, sender, &body),
        TYPE_INSTALL_DECLINE => on_decline(env, sender, &body).map_err(Failure::from),
        TYPE_INSTALL_READY => on_ready(env, sender, &body).map_err(Failure::from),
        TYPE_INSTALL_RESULT => on_result(env, sender, &body).map_err(Failure::from),
        _ => Ok(()),
    };
    if let Err(e) = result {
        let locale = user_locale(env);
        env.log_warning(
            "package mailbox frame failed to process",
            &json!({ "msg_type": msg_type, "sender": sender, "error": e.message(&locale) }),
        );
    }
}

fn outbound(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<Option<Job>, String> {
    let id = body_str(body, "job_id").unwrap_or_default();
    Ok(find_job(env, &id)?.filter(|j| j.peer == sender && j.direction == OUTBOUND))
}

fn on_accept(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<(), Failure> {
    let Some(mut job) = outbound(env, sender, body)?.filter(|j| j.state == OFFERED) else { return Ok(()) };
    let now = db_time(env.now());
    update_job(env, &mut job, &[("state", Some(ACCEPTED)), ("decided_at", Some(&now))])?;
    // A 64 MB push outlives an event call's budget; the job worker gives it the long one.
    env.enqueue(DELIVER_JOB, &json!({ "job_id": job.job_id }))?;
    Ok(())
}

/// `DELIVER_JOB`: push the bytes of an offer the receiver accepted.
pub fn deliver_accepted(env: &dyn Env, job_id: &str) -> Result<(), String> {
    let Some(mut job) = find_job(env, job_id)?.filter(|j| j.direction == OUTBOUND && j.state == ACCEPTED) else {
        return Ok(());
    };
    let locale = user_locale(env);
    deliver(env, &mut job).map_err(|f| f.message(&locale))
}

fn on_decline(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<(), String> {
    let Some(mut job) = outbound(env, sender, body)?.filter(|j| !j.is_settled()) else { return Ok(()) };
    settle(env, &mut job, DECLINED, body_str(body, "reason").as_deref())
}

fn on_ready(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<(), String> {
    let id = body_str(body, "job_id").unwrap_or_default();
    let Some(job) = find_job(env, &id)?.filter(|j| j.peer == sender && j.direction == INBOUND) else { return Ok(()) };
    // Only offers accepted on this machine may proceed; otherwise `install-ready` bypasses the decision.
    if job.state != ACCEPTED {
        return Ok(());
    }
    env.enqueue_unique(INSTALL_JOB, &format!("install-pushed:{}", job.job_id), &json!({ "job_id": job.job_id }))
}

fn on_result(env: &dyn Env, sender: &str, body: &Map<String, Value>) -> Result<(), String> {
    let Some(mut job) = outbound(env, sender, body)? else { return Ok(()) };
    let state = body_str(body, "state").unwrap_or_default();
    if ![INSTALLING, DONE, FAILED].contains(&state.as_str()) {
        return Ok(());
    }
    let version = body_str(body, "version").or(job.version.clone());
    update_job(env, &mut job, &[("state", Some(&state)), ("reason", body_str(body, "reason").as_deref()), ("version", version.as_deref())])?;
    if job.is_settled() {
        // Unpinning lets the kernel sweeper reclaim the bytes; it does not delete them.
        env.blob_pin(&job.sha256, false)?;
        let reason = job.reason.clone();
        settle(env, &mut job, &state, reason.as_deref())?;
    }
    Ok(())
}

fn reject_legacy(env: &dyn Env, sender: &str, msg_type: &str, body: &Map<String, Value>) {
    let locale = user_locale(env);
    let (kind, id, reason) = if msg_type == "adopt-request" {
        ("adopt-response", format!("adopt-response:{sender}:{}", env.now().timestamp()), i18n::t(&locale, "dchat::errors.adoption_removed"))
    } else {
        let jid = body_str(body, "job_id").unwrap_or_else(|| sender.to_string());
        (TYPE_INSTALL_DECLINE, format!("install-decline:{jid}"), i18n::t(&locale, "dchat::errors.legacy_app"))
    };
    let payload = json!({ "job_id": body.get("job_id").cloned().unwrap_or(Value::Null), "accepted": false, "reason": reason });
    // An unreachable sender is no reason to hold anything here.
    let _ = env.mailbox_send(sender, LEGACY_APP, kind, &id, &payload);
}

// ---------- InstallPushedPackageJob / PushedBlobs ----------

pub const INSTALL_JOB: &str = "install-pushed-package";
pub const DELIVER_JOB: &str = "deliver-package";

/// Artifact hashes still relied on by in-flight transfers (`PushedBlobs::inFlight`); undecided offers stay unpinned.
pub fn in_flight_pins(env: &dyn Env) -> Result<Vec<String>, String> {
    let rows = env.query(
        "SELECT DISTINCT artifact_sha256 FROM dchat_package_jobs WHERE state IN (?, ?) AND artifact_sha256 <> '' ORDER BY artifact_sha256",
        &[SENT, INSTALLING],
    )?;
    Ok(rows
        .into_iter()
        .filter_map(|r| opt(&r, "artifact_sha256"))
        .filter(|h| v::is_hex64(h))
        .collect())
}

/// Err means "retry per tries/backoff"; the job row already carries the failure.
/// Claims from `accepted` or `installing` so a job interrupted mid-install by a crash recovers when re-delivered.
pub fn install_pushed(env: &dyn Env, job_id: &str) -> Result<(), String> {
    let Some(mut job) = find_job(env, job_id)? else { return Ok(()) };
    if job.is_settled() {
        return Ok(());
    }
    let now = db_time(env.now());
    let claimed = env.execute(
        "UPDATE dchat_package_jobs SET state = ?, updated_at = ? WHERE job_id = ? AND state IN (?, ?)",
        &[INSTALLING, &now, job_id, ACCEPTED, INSTALLING],
    )?;
    if claimed == 0 {
        return Ok(());
    }
    job = find_job(env, job_id)?.ok_or("job vanished")?;
    let locale = user_locale(env);
    match materialize(env, &job).and_then(|zip| import(env, &job, &zip)) {
        Ok(version) => {
            let v = version.or(job.version.clone());
            update_job(env, &mut job, &[("state", Some(DONE)), ("version", v.as_deref()), ("reason", None)])?;
            report(env, &job);
            Ok(())
        }
        Err(f) => {
            let msg = f.message(&locale);
            update_job(env, &mut job, &[("state", Some(FAILED)), ("reason", Some(&msg))])?;
            report(env, &job);
            Err(msg)
        }
    }
}

fn materialize(env: &dyn Env, job: &Job) -> Result<Vec<u8>, Failure> {
    if !env.blob_has(&job.sha256) {
        env.blob_pull(&job.peer, &job.sha256)?;
        if !env.blob_has(&job.sha256) {
            return Err(Failure::key("dchat::errors.sender_lacks_bytes"));
        }
    }
    let bytes = env.blob_read(&job.sha256)?;
    // Re-check: the file can change between "stored" and "opened".
    if hex::encode(Sha256::digest(&bytes)) != job.sha256 {
        return Err(Failure::key("dchat::errors.sha256_mismatch"));
    }
    Ok(bytes)
}

/// `ProtectedPackage::fromManifest`.
pub fn manifest_protected(m: &Value) -> bool {
    m.get("protected").is_some_and(|p| match p {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
        Value::String(s) => !s.is_empty() && s != "0",
        _ => false,
    })
}

fn import(env: &dyn Env, job: &Job, zip_bytes: &[u8]) -> Result<Option<String>, Failure> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|_| Failure::key("dchat::errors.zip_unreadable"))?;
    let manifest: Value = {
        let mut raw = String::new();
        archive
            .by_name("manifest.json")
            .ok()
            .and_then(|mut f| f.read_to_string(&mut raw).ok())
            .and_then(|_| serde_json::from_str::<Value>(&raw).ok())
            .filter(Value::is_object)
            .ok_or_else(|| Failure::key("dchat::errors.manifest_missing"))?
    };
    if manifest.get("slug").and_then(Value::as_str) != Some(job.slug.as_str()) {
        return Err(Failure::key("dchat::errors.slug_mismatch"));
    }
    // Read the INSTALLED manifest: the sender controls the zip's `protected` flag.
    let installed = installed(env)?;
    match find_installed(&installed, &job.kind, &job.slug) {
        Some(i) if i.protected => return Err(Failure::key("dchat::errors.protected_package")),
        None if manifest_protected(&manifest) => return Err(Failure::key("dchat::errors.protected_package")),
        _ => {}
    }
    let isset = |k: &str| manifest.get(k).is_some_and(|v| !v.is_null());
    let has_daemon = isset("daemon") || isset("daemons");
    let caps = env.capabilities()?;
    if has_daemon && !caps.daemon_runner {
        return Err(Failure::key("dchat::errors.daemon_no_runner_here"));
    }
    let has_frontend = archive.file_names().any(|n| n.is_ok_and(|n| n.starts_with("frontend/")));
    if !caps.frontend_build && has_frontend {
        return Err(Failure::key("dchat::errors.frontend_no_npm_here"));
    }
    let imported = env.import_package(&job.kind, zip_bytes)?;
    Ok(imported
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| manifest.get("version").and_then(Value::as_str).map(str::to_string)))
}

fn report(env: &dyn Env, job: &Job) {
    // A failed report must not undo an install that already happened.
    let _ = env.mailbox_send(
        &job.peer,
        APP,
        TYPE_INSTALL_RESULT,
        &format!("install-result:{}:{}", job.job_id, job.state),
        &json!({ "job_id": job.job_id, "state": job.state, "reason": job.reason, "slug": job.slug, "version": job.version }),
    );
}
