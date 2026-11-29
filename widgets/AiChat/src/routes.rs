//! HTTP Routes and Handlers for AiChat widget.

use dlabs_plugin_sdk::prelude::*;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::confirmations::ConfirmationsStore;
use crate::peer_review::PeerReview;
use crate::recall::RecallQuery;
use crate::service::{self, TurnFailure};
use crate::session::{ScopeBindError, SessionStore};
use crate::settings::{EFFORT_LEVELS, PROVIDERS, SettingsStore, known_provider, provider_label};

pub fn register_routes(router: &mut Router) {
    router.get("/models", handle_models);
    router.get("/commands", handle_commands);
    router.get("/memory", handle_memory_get);
    router.put("/memory", handle_memory_put);
    router.get("/persona", handle_persona_get);
    router.put("/persona", handle_persona_put);
    router.get("/settings", handle_settings_get);
    router.put("/settings", handle_settings_put);
    router.get("/agent/confirmations", handle_confirmations_index);
    router.post("/agent/confirmations/:id/approve", handle_confirmations_approve);
    router.post("/agent/confirmations/:id/reject", handle_confirmations_reject);
    router.get("/peer-review", handle_peer_review_index);
    router.post("/peer-review/:id/accept", handle_peer_review_accept);
    router.post("/peer-review/:id/discard", handle_peer_review_discard);
    router.get("/recall", handle_recall);
    // Literal paths before the `:session` ones, so `turns` is never read as a session id.
    router.post("/turns/:turn/done", handle_turn_done);
    router.get("/:session/turns/:turn", handle_turn_get);
    router.get("/:session/state", handle_session_state);
    router.post("/:session/peer-data", handle_mark_peer_data);
    router.post("/:session/message", handle_send_message);
}

// ==========================================
// MODELS & COMMANDS
// ==========================================

/// `?session=` lists the provider that chat is locked to, `?provider=` the asked one, else the owner default.
fn handle_models(req: Request) -> Result<Response, ApiError> {
    let params = req.query_params();
    let session = params.get("session").map(String::as_str).filter(|s| !s.is_empty());
    let provider = match session {
        Some(s) => Some(service::session_provider(s)),
        None => params.get("provider").map(String::as_str).filter(|p| !p.is_empty()),
    };
    let mut out = service::models(provider);
    out["efforts"] = json!(EFFORT_LEVELS);
    Ok(Response::json(&out))
}

pub fn handle_commands(_req: Request) -> Result<Response, ApiError> {
    let mut commands = vec![
        json!({"id": "context", "name": "context", "desc": "Show context window usage of this session", "source": "Built-in"}),
        json!({"id": "cost", "name": "cost", "desc": "Show subscription quota/limit usage", "source": "Built-in"}),
    ];
    let mut seen = commands.iter().filter_map(|command| command["id"].as_str().map(str::to_owned)).collect::<std::collections::HashSet<_>>();
    commands.extend(scan_skill_dir("workspace.claude", "skills", "Project", &mut seen));
    commands.extend(scan_skill_dir("home.claude", "skills", "User", &mut seen));
    commands.extend(scan_plugin_skills(&mut seen));
    Ok(Response::json(&json!({ "commands": commands })))
}

fn scan_skill_dir(scope: &str, path: &str, source: &str, seen: &mut std::collections::HashSet<String>) -> Vec<Value> {
    let host = crate::host::host();
    let Ok(entries) = host.file_list(scope, path) else { return Vec::new() };
    let mut commands = Vec::new();
    for entry in entries {
        let skill_path = format!("{path}/{entry}/SKILL.md");
        let Some(content) = host.file_read(scope, &skill_path).and_then(|bytes| String::from_utf8(bytes).ok()) else { continue };
        if let Some(command) = parse_skill(&content, source) {
            if seen.insert(command["id"].as_str().unwrap_or_default().to_owned()) { commands.push(command); }
        }
    }
    commands
}

pub fn parse_skill(content: &str, source: &str) -> Option<Value> {
    let trimmed = content.trim_start();
    let frontmatter = trimmed.strip_prefix("---")?.trim_start_matches(['\r', '\n', ' ', '\t']);
    let end = frontmatter.find("\n---")?;
    let mut name = None;
    let mut desc = String::new();
    for line in frontmatter[..end].lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("name:") {
            let val = value.trim().trim_matches('"').trim_matches('\'');
            if !val.is_empty() {
                name = Some(val);
            }
        } else if let Some(value) = line.strip_prefix("description:") {
            desc = value.trim().trim_matches('"').trim_matches('\'').to_owned();
        }
    }
    let name = name.filter(|n| !n.is_empty())?;
    Some(json!({"id": name, "name": name, "desc": desc, "source": source}))
}

fn normalize_slash_path(raw: &str) -> String {
    let replaced = raw.trim().replace('\\', "/");
    let mut out = replaced.trim_end_matches('/').to_string();
    // Normalize Windows drive letter casing (C:/... vs c:/...) for prefix comparison.
    let bytes = out.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let lower = (bytes[0] as char).to_ascii_lowercase();
        out.replace_range(0..1, &lower.to_string());
    }
    out
}

/// Resolves an `installPath` relative to `~/.claude` only when it genuinely resides under `home_dir/.claude`.
pub fn plugin_skills_subpath(install_path: &str, home_dir: Option<&str>) -> Option<String> {
    let home = home_dir.map(normalize_slash_path).filter(|h| !h.is_empty())?;
    let norm = normalize_slash_path(install_path);
    if norm.is_empty() || norm.split('/').any(|part| part == ".." || part == ".") {
        return None;
    }
    let expected_root = format!("{home}/.claude");
    let rest = norm.strip_prefix(&expected_root)?;
    let rel = rest.strip_prefix('/')?.trim_start_matches('/');
    if rel.is_empty() {
        Some("skills".to_string())
    } else {
        Some(format!("{rel}/skills"))
    }
}

fn scan_plugin_skills(seen: &mut std::collections::HashSet<String>) -> Vec<Value> {
    let host = crate::host::host();
    let home_dir = host.setting("kernel.home_dir");
    let Some(registry) = host.file_read("home.claude", "plugins/installed_plugins.json")
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()) else { return Vec::new() };
    let Some(plugins) = registry.get("plugins").and_then(Value::as_object) else { return Vec::new() };
    let mut commands = Vec::new();
    for (key, installs) in plugins {
        let plugin = key.split('@').next().unwrap_or(key);
        let Some(installs) = installs.as_array() else { continue };
        for install in installs {
            let Some(path) = install.get("installPath").and_then(Value::as_str).filter(|path| !path.is_empty()) else { continue };
            let Some(root) = plugin_skills_subpath(path, home_dir.as_deref()) else { continue };
            let Ok(entries) = host.file_list("home.claude", &root) else { continue };
            for entry in entries {
                let skill_path = format!("{root}/{entry}/SKILL.md");
                let Some(content) = host.file_read("home.claude", &skill_path).and_then(|bytes| String::from_utf8(bytes).ok()) else { continue };
                if let Some(command) = parse_skill(&content, &format!("Plugin ({plugin})")) {
                    if seen.insert(command["id"].as_str().unwrap_or_default().to_owned()) { commands.push(command); }
                }
            }
        }
    }
    commands
}

// ==========================================
// MEMORY & PERSONA
// ==========================================

fn handle_memory_get(_req: Request) -> Result<Response, ApiError> {
    let content = PeerReview::read_file("MEMORY.md");
    Ok(Response::json(&json!({ "content": content })))
}

#[derive(Deserialize)]
struct ContentPayload {
    content: Option<String>,
}

fn handle_memory_put(req: Request) -> Result<Response, ApiError> {
    let payload: ContentPayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;
    let content = payload.content.unwrap_or_default();
    if content.len() > 100_000 {
        return Err(ApiError::unprocessable("content", "Content exceeds max length of 100,000 characters."));
    }

    PeerReview::write_file("MEMORY.md", &content)
        .map_err(|e| ApiError::internal("storage", e))?;

    let updated = PeerReview::read_file("MEMORY.md");
    Ok(Response::json(&json!({ "content": updated })))
}

fn handle_persona_get(_req: Request) -> Result<Response, ApiError> {
    let content = PeerReview::read_file("PERSONA.md");
    Ok(Response::json(&json!({ "content": content })))
}

fn handle_persona_put(req: Request) -> Result<Response, ApiError> {
    let payload: ContentPayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;
    let content = payload.content.unwrap_or_default();
    if content.len() > 8_000 {
        return Err(ApiError::unprocessable("content", "Content exceeds max length of 8,000 characters."));
    }

    PeerReview::write_file("PERSONA.md", &content)
        .map_err(|e| ApiError::internal("storage", e))?;

    let updated = PeerReview::read_file("PERSONA.md");
    Ok(Response::json(&json!({ "content": updated })))
}

// ==========================================
// SETTINGS
// ==========================================

fn settings_payload() -> Value {
    let cfg = SettingsStore::get_config();
    let status = service::connection_status();
    // The core owns binary detection and the Codex home; the daemon report only says what it can run now.
    let core = service::core_provider_status();
    let daemon = |p: &str| status["providers"].get(p).cloned().unwrap_or(Value::Null);
    let providers: Map<String, Value> = PROVIDERS
        .iter()
        .map(|p| {
            let settings = cfg.provider(p);
            let info = daemon(p);
            let core_entry = &core[p];
            (
                p.to_string(),
                json!({
                    "label": provider_label(p),
                    "models": settings.models,
                    "default_model": settings.default_model,
                    "available": core_entry.get("available").and_then(Value::as_bool).unwrap_or(false),
                    "reason": core_entry.get("reason").cloned().unwrap_or(Value::Null),
                    "home": core_entry.get("home").cloned().unwrap_or(Value::Null),
                    "binary": core_entry.get("binary").and_then(Value::as_str).unwrap_or(""),
                    // what aichatd itself reports: a provider without a write guard only gets read-only tools
                    "daemon": info,
                }),
            )
        })
        .collect();
    let claude_cli = status["claude_cli"].as_str().unwrap_or("");
    json!({
        "enabled": cfg.enabled,
        "connection": {
            "daemon_running": status["daemon_running"],
            "claude_cli": claude_cli,
            "claude_detected": !claude_cli.is_empty() || daemon("claude").get("available") == Some(&Value::Bool(true)),
            "auth": status["auth"],
            "active_sessions": status["active_sessions"],
        },
        "rate_per_minute": cfg.rate_per_minute,
        "daily_cost_cap": cfg.daily_cost_cap,
        "currency": cfg.currency,
        "usd_to_idr_rate": cfg.usd_to_idr_rate,
        "spent_today": SettingsStore::get_spent_today(),
        "default_provider": cfg.owner_provider(),
        "system_message": cfg.system_message,
        "providers": providers,
    })
}

fn handle_settings_get(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&settings_payload()))
}

#[derive(Deserialize)]
struct SettingsUpdatePayload {
    enabled: Option<bool>,
    rate_per_minute: Option<u32>,
    daily_cost_cap: Option<f64>,
    currency: Option<String>,
    usd_to_idr_rate: Option<f64>,
    default_provider: Option<String>,
    default_model: Option<String>,
    system_message: Option<String>,
}

fn handle_settings_put(req: Request) -> Result<Response, ApiError> {
    let payload: SettingsUpdatePayload = req.json().map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;
    if payload.rate_per_minute.is_some_and(|r| r > 600) {
        return Err(ApiError::unprocessable("rate_per_minute", "The rate per minute may not be greater than 600."));
    }
    if payload.daily_cost_cap.is_some_and(|c| !(0.0..=1000.0).contains(&c)) {
        return Err(ApiError::unprocessable("daily_cost_cap", "The daily cost cap must be between 0 and 1000."));
    }
    if payload.currency.as_deref().is_some_and(|c| c != "usd" && c != "idr") {
        return Err(ApiError::unprocessable("currency", "The selected currency is invalid."));
    }
    if payload.default_provider.as_deref().is_some_and(|p| !PROVIDERS.contains(&p)) {
        return Err(ApiError::unprocessable("default_provider", "The selected default provider is invalid."));
    }
    if payload.default_model.as_deref().is_some_and(|m| m.chars().count() > 100) {
        return Err(ApiError::unprocessable("default_model", "The default model may not be greater than 100 characters."));
    }
    if payload.system_message.as_deref().is_some_and(|m| m.chars().count() > 4000) {
        return Err(ApiError::unprocessable("system_message", "The system message may not be greater than 4000 characters."));
    }

    let mut cfg = SettingsStore::get_config();
    if let Some(en) = payload.enabled {
        cfg.enabled = en;
    }
    if let Some(r) = payload.rate_per_minute {
        cfg.rate_per_minute = r;
    }
    if let Some(c) = payload.daily_cost_cap {
        cfg.daily_cost_cap = c;
    }
    if let Some(cur) = payload.currency {
        cfg.currency = cur;
    }
    if let Some(rate) = payload.usd_to_idr_rate {
        cfg.usd_to_idr_rate = rate;
    }
    if let Some(p) = payload.default_provider {
        cfg.default_provider = known_provider(&p).to_string();
    }
    if let Some(model) = payload.default_model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()) {
        let provider = cfg.owner_provider().to_string();
        cfg.providers.entry(provider).or_default().default_model = model;
    }
    if let Some(sm) = payload.system_message {
        cfg.system_message = sm;
    }

    SettingsStore::update_config(&cfg).map_err(|e| ApiError::internal("settings", e))?;
    Ok(Response::json(&settings_payload()))
}

// ==========================================
// AGENT CONFIRMATIONS
// ==========================================

fn handle_confirmations_index(_req: Request) -> Result<Response, ApiError> {
    let list = ConfirmationsStore::list_pending()
        .map_err(|e| ApiError::internal("db", e))?;
    Ok(Response::json(&json!({ "confirmations": list })))
}

fn handle_confirmations_approve(req: Request) -> Result<Response, ApiError> {
    let id = req.param("id").unwrap_or("");
    let res = ConfirmationsStore::approve(id)
        .map_err(|e| ApiError::internal("db", e))?;
    match res {
        Some(conf) => Ok(Response::json(&json!({ "confirmation": conf }))),
        None => Err(ApiError::new(409, "agent_mesh.confirmation_gone", "Confirmation gone or already decided.")),
    }
}

fn handle_confirmations_reject(req: Request) -> Result<Response, ApiError> {
    let id = req.param("id").unwrap_or("");
    let res = ConfirmationsStore::reject(id)
        .map_err(|e| ApiError::internal("db", e))?;
    match res {
        Some(conf) => Ok(Response::json(&json!({ "confirmation": conf }))),
        None => Err(ApiError::new(409, "agent_mesh.confirmation_gone", "Confirmation gone or already decided.")),
    }
}

// ==========================================
// PEER REVIEW
// ==========================================

fn handle_peer_review_index(_req: Request) -> Result<Response, ApiError> {
    let items = PeerReview::pending();
    Ok(Response::json(&json!({ "items": items })))
}

fn handle_peer_review_accept(req: Request) -> Result<Response, ApiError> {
    let id = req.param("id").unwrap_or("");
    if PeerReview::accept(id) {
        Ok(Response::json(&json!({ "ok": true })))
    } else {
        Err(ApiError::not_found("peer_review", "Review gone or not found."))
    }
}

fn handle_peer_review_discard(req: Request) -> Result<Response, ApiError> {
    let id = req.param("id").unwrap_or("");
    if PeerReview::discard(id) {
        Ok(Response::json(&json!({ "ok": true })))
    } else {
        Err(ApiError::not_found("peer_review", "Review gone or not found."))
    }
}

// ==========================================
// RECALL QUERY
// ==========================================

fn handle_recall(req: Request) -> Result<Response, ApiError> {
    let params = req.query_params();
    let q = params.get("q").map(|s| s.as_str()).unwrap_or("");
    let limit = params.get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(10);

    let matches = RecallQuery::search(q, limit)
        .map_err(|e| ApiError::internal("recall", e))?;

    Ok(Response::json(&json!({ "results": matches })))
}

// ==========================================
// SESSION STATE & SEND MESSAGE
// ==========================================

fn handle_session_state(req: Request) -> Result<Response, ApiError> {
    let session_id = req.param("session").unwrap_or("");
    let peer_data = SessionStore::has_peer_data(session_id);
    // The chat's scope ({provider, ref, label}) tells the core which project this chat belongs to, so a scoped chat
    // never has to name a project in its own arguments.
    let scope = SessionStore::find(session_id)
        .ok()
        .flatten()
        .and_then(|session| session.scope);
    Ok(Response::json(&json!({ "peer_data": peer_data, "scope": scope })))
}

/// The core MCP server marks a chat once a tool handed it member-written content; a mark is never cleared.
fn handle_mark_peer_data(req: Request) -> Result<Response, ApiError> {
    let session_id = req.param("session").unwrap_or("");
    SessionStore::mark_peer_data(session_id).map_err(|e| ApiError::internal("db", e))?;
    Ok(Response::json(&json!({ "peer_data": SessionStore::has_peer_data(session_id) })))
}

#[derive(Deserialize)]
struct SendMessagePayload {
    text: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    scope: Option<Value>,
}

fn handle_send_message(req: Request) -> Result<Response, ApiError> {
    let session_id = req.param("session").unwrap_or("");

    // Reject p2p-* sessions
    if session_id.starts_with("p2p-") {
        return Err(ApiError::unprocessable(
            "session",
            "This session belongs to the P2P contact path and cannot be opened from AI Chat.",
        ));
    }

    let payload: SendMessagePayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;

    let text = match payload.text {
        Some(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => return Err(ApiError::unprocessable("text", "Message text is required.")),
    };

    if text.len() > 8_000 {
        return Err(ApiError::unprocessable("text", "Message text exceeds maximum length of 8,000 characters."));
    }

    let cfg = SettingsStore::get_config();

    // 1. One reply at a time per chat: a second send would interleave two turns in one transcript.
    if let Some(turn) = crate::turns::busy_turn(session_id) {
        return Ok(Response::status_json(
            409,
            &json!({ "message": "The previous reply in this chat is still being written.", "turn": turn }),
        ));
    }

    // 2. Anti-flood rate limit
    if let Err(wait_sec) = SettingsStore::check_rate_limit(session_id, cfg.rate_per_minute) {
        return Err(ApiError::new(
            429,
            "rate_limit",
            format!("Too many messages — wait {wait_sec} seconds and try again."),
        ));
    }

    // 3. Daily cost cap
    if cfg.daily_cost_cap > 0.0 {
        let spent = SettingsStore::get_spent_today();
        if spent >= cfg.daily_cost_cap {
            return Err(ApiError::new(
                429,
                "cost_limit",
                format!("Daily AI cost limit (${:.2}) reached — try again tomorrow.", cfg.daily_cost_cap),
            ));
        }
    }

    // 4. Bind scope: the session's, fixed at its first scoped send; a request can only repeat it
    let requested_scope = payload.scope.as_ref();
    match SessionStore::bind_scope(session_id, requested_scope, cfg.owner_provider()) {
        Ok(_) => {}
        Err(ScopeBindError::Conflict) => {
            return Err(ApiError::unprocessable("scope", "This chat belongs to another app or project. Start a new chat there."));
        }
        Err(ScopeBindError::DatabaseError(e)) => return Err(ApiError::internal("db", e)),
    }

    // 5. A scope block holding member-written text marks the chat like any peer content
    if let Some(sc) = requested_scope
        && (sc.get("peer_content").and_then(Value::as_bool).unwrap_or(false)
            || sc.get("focus").and_then(|f| f.get("peer_content")).and_then(Value::as_bool).unwrap_or(false))
    {
        let _ = SessionStore::mark_peer_data(session_id);
    }

    let model = service::accepted_model(payload.model.as_deref(), Some(service::session_provider(session_id)));
    // The turn runs in the daemon: 202 while it writes, the finished reply when it answered at once.
    match crate::turns::start_message(session_id, &text, model, payload.effort.as_deref(), None) {
        Ok(out) => {
            let status = if out.get("status").and_then(Value::as_str) == Some("running") { 202 } else { 200 };
            Ok(Response::status_json(status, &out))
        }
        Err(TurnFailure::Validation(message) | TurnFailure::Refused(message)) => Err(ApiError::unprocessable("ai", message)),
    }
}

/// One turn of this chat: running, or the finished reply.
fn handle_turn_get(req: Request) -> Result<Response, ApiError> {
    let session_id = req.param("session").unwrap_or("");
    let turn_id = req.param("turn").unwrap_or("");
    match crate::turns::find(turn_id, session_id) {
        Some(row) => Ok(Response::json(&crate::turns::turn_status(row))),
        None => Err(ApiError::not_found("turn", "Unknown reply.")),
    }
}

/// The daemon's completion callback; the answer is read back, so the body carries nothing.
fn handle_turn_done(req: Request) -> Result<Response, ApiError> {
    let turn_id = req.param("turn").unwrap_or("");
    if let Some(row) = crate::turns::find_by_id(turn_id) {
        crate::turns::turn_status(row);
    }
    Ok(Response::json(&json!({ "ok": true })))
}
