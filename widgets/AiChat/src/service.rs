//! Turns through aichatd: owner chats on the provider each chat is locked to, and DChat contact replies on the isolated route.

use crate::host::{HttpReply, host};
use crate::peer_review::PeerReview;
use crate::session::{AiChatSession, SessionStore};
use crate::settings::{EFFORT_LEVELS, GuardConfig, SettingsStore, known_provider, provider_label};
use crate::support::{RateLimiter, cache_get, cache_put, neutralize_at};
use serde_json::{Map, Value, json};

/// Built-in tools of an owner session once its chat holds member data: read only.
pub const PEER_DATA_TOOLS: &[&str] = &["Read"];

const MODELS_CACHE_KEY: &str = "ai-chat:models";
const PROVIDERS_CACHE_KEY: &str = "ai-chat:providers";

#[derive(Debug, Clone, PartialEq)]
pub enum TurnFailure {
    /// Shown to the owner (`422`, field `ai`).
    Validation(String),
    /// A contact turn the guard refused; never sent to the provider.
    Refused(String),
}

impl TurnFailure {
    pub fn message(&self) -> &str {
        match self {
            TurnFailure::Validation(m) | TurnFailure::Refused(m) => m,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnOutcome {
    pub reply: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
}

/// A kernel service port from the host-owned `kernel.ports` setting, else the production default.
pub fn kernel_port(service: &str, default: u16) -> u16 {
    host()
        .setting("kernel.ports")
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|ports| ports.get(service).and_then(Value::as_u64))
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(default)
}

pub fn aichatd_base() -> String {
    format!("http://127.0.0.1:{}", kernel_port("ai_chat", 3037))
}

/// The core's provider report: binaries, `reason` and the Codex home the core itself will use.
pub fn core_provider_status() -> Value {
    let url = format!("http://127.0.0.1:{}/api/ai/status", kernel_port("core", 5758));
    host()
        .http("GET", &url, &[("accept", "application/json"), ("x-dlabsos-request", "1")], None)
        .ok()
        .map(|reply| reply.json())
        .unwrap_or(Value::Null)
}

/// Codex is refused before any daemon call when it has no login of its own; the core knows the home.
pub fn codex_login_refusal(status: &Value) -> Option<String> {
    let codex = status.get("codex")?;
    if codex.get("reason").and_then(Value::as_str) != Some("needs_own_login") {
        return None;
    }
    let home = codex.get("home").and_then(Value::as_str).unwrap_or("the DLabsOS Codex home");
    Some(format!(
        "Codex needs its own login for DLabsOS: run `codex login` with CODEX_HOME={home} once in a terminal. Until then, start a new chat on another provider."
    ))
}

/// Loopback URL of this session's state, asked by the daemon's write guard before each write.
pub fn peer_state_url(session_id: &str) -> String {
    let encoded: String = session_id
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    format!("http://127.0.0.1:{}/api/ai-chat/{encoded}/state", kernel_port("core", 5758))
}

/// The core's `dlabs` MCP server for an owner chat; the runtime adds the token, the session header keys the chat's taint.
pub fn dlabs_mcp_servers(session_id: &str) -> Value {
    json!({
        "dlabs": {
            "type": "http",
            "url": format!("http://127.0.0.1:{}/mcp/dlabs", kernel_port("core", 5758)),
            "headers": { "X-AiChat-Session": session_id },
        }
    })
}

fn aichatd_get(path: &str) -> Option<HttpReply> {
    host().http("GET", &format!("{}{path}", aichatd_base()), &[("accept", "application/json")], None).ok()
}

/// The CLI's model menu for `provider` (cached; an empty answer only briefly), else the configured list.
pub fn models(provider: Option<&str>) -> Value {
    let cfg = SettingsStore::get_config();
    let provider = provider.map(known_provider).unwrap_or_else(|| cfg.owner_provider());
    let settings = cfg.provider(provider);
    let cache_key = if provider == "claude" { MODELS_CACHE_KEY.to_string() } else { format!("{MODELS_CACHE_KEY}:{provider}") };
    let mut list = match cache_get(&cache_key).and_then(|v| v.as_array().cloned()) {
        Some(cached) => cached,
        None => {
            let found = platform_models(provider);
            cache_put(&cache_key, &Value::Array(found.clone()), Some(if found.is_empty() { 60 } else { 600 }));
            found
        }
    };
    if list.is_empty() {
        list = settings
            .models
            .iter()
            .map(|m| m.trim())
            .filter(|m| !m.is_empty())
            .map(|id| json!({"id": id, "name": id, "desc": "", "efforts": []}))
            .collect();
    }
    json!({"models": list, "default_model": settings.default_model.trim(), "provider": provider})
}

fn platform_models(provider: &str) -> Vec<Value> {
    let path = if provider == "claude" { "/v1/models".to_string() } else { format!("/v1/models?provider={provider}") };
    let Some(reply) = aichatd_get(&path).filter(HttpReply::successful) else { return Vec::new() };
    let body = reply.json();
    body.get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m.get("id").and_then(Value::as_str).map(str::trim).filter(|id| !id.is_empty())?;
            let text = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let efforts: Vec<&str> = m
                .get("efforts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|e| EFFORT_LEVELS.contains(e))
                .collect();
            let name = Some(text("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| id.to_string());
            Some(json!({"id": id, "name": name, "desc": text("desc"), "efforts": efforts}))
        })
        .collect()
}

/// A model id the owner may pick for that provider, or None (= the platform default) when it is no longer offered.
pub fn accepted_model(model: Option<&str>, provider: Option<&str>) -> Option<String> {
    let model = model.map(str::trim).filter(|m| !m.is_empty())?;
    let cfg = SettingsStore::get_config();
    let provider = provider.map(known_provider).unwrap_or_else(|| cfg.owner_provider());
    if model == cfg.provider(provider).default_model.trim() {
        return Some(model.to_string());
    }
    let menu = models(Some(provider));
    let offered = menu["models"].as_array().into_iter().flatten().any(|m| m["id"] == model) || menu["default_model"] == model;
    offered.then(|| model.to_string())
}

/// Locked once the chat has run a turn; before that it follows the current default.
pub fn session_provider(session_id: &str) -> &'static str {
    match SessionStore::find(session_id).ok().flatten() {
        Some(s) if s.started => known_provider(&s.provider),
        _ => SettingsStore::get_config().owner_provider(),
    }
}

/// Used when aichatd predates the providers report: Claude is the only provider such a daemon can run.
fn known_capabilities(provider: &str) -> Value {
    if provider == "claude" { json!({"available": true, "capabilities": ["write_guard"], "isolated_ok": true}) } else { json!({}) }
}

/// What aichatd reports per provider (capabilities, availability), cached for a minute.
pub fn provider_info(provider: &str) -> Value {
    let providers = match cache_get(PROVIDERS_CACHE_KEY) {
        Some(cached) => cached,
        None => {
            let found = aichatd_get("/healthz")
                .filter(HttpReply::successful)
                .and_then(|r| r.json().get("providers").cloned())
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            cache_put(PROVIDERS_CACHE_KEY, &found, Some(60));
            found
        }
    };
    providers.get(provider).cloned().filter(Value::is_object).unwrap_or_else(|| known_capabilities(provider))
}

/// Peers are answered only by a provider that keeps them away from the owner's data and money; Claude is the fallback.
pub fn isolated_provider() -> &'static str {
    let wanted = known_provider(&SettingsStore::get_config().isolated_provider);
    if wanted != "claude" && provider_info(wanted).get("isolated_ok") == Some(&Value::Bool(true)) { wanted } else { "claude" }
}

pub fn provider_has_write_guard(provider: &str) -> bool {
    provider == "claude"
        || provider_info(provider).get("capabilities").and_then(Value::as_array).is_some_and(|caps| caps.iter().any(|c| c == "write_guard"))
}

/// Daemon status for Settings; a dead daemon yields `daemon_running: false`, not an error.
pub fn connection_status() -> Value {
    let down = json!({"daemon_running": false, "claude_cli": "", "auth": "", "active_sessions": 0, "providers": {}});
    let Some(reply) = aichatd_get("/healthz").filter(HttpReply::successful) else { return down };
    let body = reply.json();
    json!({
        "daemon_running": true,
        "claude_cli": body.get("claude_cli").and_then(Value::as_str).unwrap_or(""),
        "auth": body.get("auth").and_then(Value::as_str).unwrap_or(""),
        "active_sessions": body.get("active_sessions").and_then(Value::as_u64).unwrap_or(0),
        "providers": body.get("providers").cloned().filter(Value::is_object).unwrap_or_else(|| json!({})),
    })
}

/// "Not logged in" from the CLI means it failed to READ credentials, not that the user is logged out, so say that.
pub fn describe_daemon_error(error: &str, provider: &str, code: &str) -> String {
    if error.is_empty() {
        return "aichatd failed to process the message.".into();
    }
    if provider == "agy" && code == "auth" {
        return "Antigravity is not logged in for the account aichatd runs as. Run `agy` once in a terminal, sign in, then resend this message.".into();
    }
    if code == "provider_unavailable" {
        if provider == "codex" && error.contains("codex login") {
            return format!("{error} Until then, start a new chat on another provider.");
        }
        return format!("{} CLI was not found by aichatd. Install it, or choose another provider in AI Chat settings.", provider_label(provider));
    }
    if ["Not logged in", "Login expired", "Please run /login"].iter().any(|m| error.contains(m)) {
        let source = if cfg!(windows) { "Claude Code credential store in the user profile" } else { "macOS login (Keychain ACL)" };
        return format!(
            "Claude CLI cannot read credentials from the {source}. Run `claude login` in a terminal, then resend this message. Original CLI message: {error}"
        );
    }
    error.to_string()
}

pub fn with_scope(text: &str, scope_context: Option<&str>) -> String {
    match scope_context {
        Some(ctx) => format!("Context of this chat, from the app window the owner has it open in:\n{ctx}\n\nOwner message:\n{text}"),
        None => text.to_string(),
    }
}

/// The CLI reads `@file` even without tools.
pub fn neutralize_mentions(text: &str) -> String {
    neutralize_at(text)
}

/// Text appended to the daemon's system prompt, stable to volatile: persona, optional system message, MEMORY.md.
fn append_prompt(cfg: &GuardConfig) -> Option<String> {
    let mut parts = Vec::new();
    let persona = PeerReview::read_file("PERSONA.md");
    let persona = if persona.trim().is_empty() { include_str!("../resources/persona.md").trim().to_string() } else { persona.trim().to_string() };
    if !persona.is_empty() {
        parts.push(persona);
    }
    if !cfg.system_message.trim().is_empty() {
        parts.push(format!("# Instruksi tambahan\n{}", cfg.system_message.trim()));
    }
    let memory = PeerReview::read_file("MEMORY.md");
    if !memory.trim().is_empty() {
        parts.push(format!("# Memori tentang user (MEMORY.md)\n{}", memory.trim()));
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// One owner turn; a provider without an in-turn write guard never gets write tools, even in a clean chat.
pub fn send_message(
    session_id: &str,
    text: &str,
    model: Option<String>,
    effort: Option<&str>,
    scope_context: Option<&str>,
) -> Result<Value, TurnFailure> {
    let cfg = SettingsStore::get_config();
    let peer_data = SessionStore::has_peer_data(session_id);
    let before = (!peer_data).then(PeerReview::snapshot);

    let session = prepare_turn(&cfg, session_id)?;
    let provider = known_provider(&session.provider);
    let model = model.or_else(|| Some(cfg.provider(provider).default_model)).filter(|m| !m.is_empty());
    let fields = owner_turn_fields(&cfg, session_id, model, effort);
    let body = turn_body(&session, provider, &with_scope(text, scope_context), fields);

    let out = run_turn(&cfg, &session, body, "messages", false, Some(text), provider);
    if let Some(before) = before
        && SessionStore::has_peer_data(session_id)
    {
        PeerReview::guard(&before);
    }
    let out = out?;
    Ok(json!({
        "reply": out.reply,
        "usage": {"input_tokens": out.input_tokens, "output_tokens": out.output_tokens},
        "peer_data": SessionStore::has_peer_data(session_id),
    }))
}

/// The enabled check plus the row's provider lock; every turn path starts here.
pub fn prepare_turn(cfg: &GuardConfig, session_id: &str) -> Result<AiChatSession, TurnFailure> {
    if !cfg.enabled {
        return Err(TurnFailure::Validation("AI is not enabled. Enable it from the AI Config page.".into()));
    }
    let provider = session_provider(session_id);
    let mut session = SessionStore::first_or_create(session_id, provider).map_err(TurnFailure::Validation)?;
    if !session.started && session.provider != provider {
        session = SessionStore::move_to_provider(session_id, provider).map_err(TurnFailure::Validation)?;
    }
    if known_provider(&session.provider) == "codex"
        && let Some(refusal) = codex_login_refusal(&core_provider_status())
    {
        return Err(TurnFailure::Validation(refusal));
    }
    Ok(session)
}

/// The prompt, model, tools and write guard of an owner turn.
pub fn owner_turn_fields(cfg: &GuardConfig, session_id: &str, model: Option<String>, effort: Option<&str>) -> Map<String, Value> {
    let peer_data = SessionStore::has_peer_data(session_id);
    let provider = session_provider(session_id);
    let mut fields = Map::new();
    fields.insert("model".into(), json!(model));
    fields.insert("effort".into(), json!(effort.filter(|e| EFFORT_LEVELS.contains(e))));
    fields.insert("append_prompt".into(), json!(append_prompt(cfg)));
    fields.insert("mcp_servers".into(), dlabs_mcp_servers(session_id));
    if peer_data || !provider_has_write_guard(provider) {
        fields.insert("tools".into(), json!(PEER_DATA_TOOLS));
    } else {
        fields.insert("peer_state_url".into(), json!(peer_state_url(session_id)));
    }
    fields
}

/// The daemon body of one turn: only non-Claude turns name a provider, so a daemon that predates providers keeps accepting Claude turns.
pub fn turn_body(session: &AiChatSession, provider: &str, text: &str, fields: Map<String, Value>) -> Map<String, Value> {
    let mut body = Map::new();
    body.insert("text".into(), json!(text));
    body.insert("started".into(), json!(session.started));
    if provider != "claude" {
        body.insert("provider".into(), json!(provider));
        body.insert("resume_handle".into(), json!(session.provider_session_id));
    }
    body.extend(fields);
    body
}

/// Reply inside a DChat conversation. The session is new every turn: the prompt already carries the recent messages,
/// so deleted ones and an outdated "about" text do not linger in a transcript.
pub fn answer_dchat(topic: &str, conversation: &str, system_prompt: &str) -> Result<String, TurnFailure> {
    let session_id = format!("p2p-delegate:{topic}");
    guard_contact(&session_id)?;
    let provider = isolated_provider();
    SessionStore::renew(&session_id, provider).map_err(TurnFailure::Validation)?;
    let cfg = SettingsStore::get_config();
    let session = SessionStore::first_or_create(&session_id, provider).map_err(TurnFailure::Validation)?;
    let mut fields = Map::new();
    fields.insert("append_prompt".into(), json!(system_prompt));
    fields.insert("model".into(), json!(cfg.dchat_model));
    let body = turn_body(&session, provider, conversation, fields);
    run_turn(&cfg, &session, body, "isolated-messages", true, None, provider).map(|o| o.reply)
}

/// Longest contact question answered.
pub const CONTACT_QUESTION_MAX: usize = 4000;

/// A contact's legacy `dagent/query` in that contact's own isolated session, with the contact persona only.
pub fn answer_contact(session_id: &str, text: &str) -> Result<String, TurnFailure> {
    let question = text.trim();
    if question.is_empty() {
        return Err(TurnFailure::Refused("Empty question.".into()));
    }
    if question.chars().count() > CONTACT_QUESTION_MAX {
        return Err(TurnFailure::Refused(format!("Question too long (max {CONTACT_QUESTION_MAX} characters).")));
    }
    guard_contact(session_id)?;
    let cfg = SettingsStore::get_config();
    let provider = isolated_provider();
    let session = SessionStore::first_or_create(session_id, provider).map_err(TurnFailure::Validation)?;
    let mut fields = Map::new();
    fields.insert("append_prompt".into(), json!(include_str!("../resources/contact-persona.md").trim()));
    let body = turn_body(&session, provider, &wrap_contact_question(question), fields);
    run_turn(&cfg, &session, body, "isolated-messages", true, None, provider).map(|o| o.reply)
}

/// Contact text between markers that change with every message, so the text cannot close them.
pub fn wrap_contact_question(question: &str) -> String {
    let tag = hex::encode(&uuid::Uuid::new_v4().as_bytes()[..6]);
    format!("Question from a contact (marker {tag}):\n<<<{tag}\n{}\n{tag}>>>", neutralize_mentions(question))
}

fn guard_contact(session_id: &str) -> Result<(), TurnFailure> {
    let cfg = SettingsStore::get_config();
    let limits = [
        ("ai-chat-contact:global".to_string(), i64::from(cfg.contact_global_rate_per_minute.max(1))),
        (format!("ai-chat-contact:{session_id}"), i64::from(cfg.contact_rate_per_minute.max(1))),
    ];
    if limits.iter().any(|(key, max)| RateLimiter::too_many_attempts(key, *max)) {
        return Err(TurnFailure::Refused("Too many questions — try again shortly.".into()));
    }
    if cfg.contact_daily_cost_cap <= 0.0 || SettingsStore::contact_spent_today() >= cfg.contact_daily_cost_cap {
        return Err(TurnFailure::Refused("The assistant is not accepting questions today.".into()));
    }
    for (key, _) in &limits {
        RateLimiter::hit(key, 60);
    }
    Ok(())
}

fn run_turn(
    cfg: &GuardConfig,
    session: &AiChatSession,
    body: Map<String, Value>,
    route: &str,
    contact: bool,
    log_text: Option<&str>,
    provider: &str,
) -> Result<TurnOutcome, TurnFailure> {
    if !cfg.enabled {
        return Err(TurnFailure::Validation("AI is not enabled. Enable it from the AI Config page.".into()));
    }
    let payload = Value::Object(body).to_string();
    let url = format!("{}/v1/sessions/{}/{route}", aichatd_base(), session.agent_session_id);
    let reply = host()
        .http("POST", &url, &[("content-type", "application/json"), ("accept", "application/json")], Some(payload.as_bytes()))
        .map_err(|_| TurnFailure::Validation("aichatd is unreachable — make sure the agent runtime is running.".into()))?;
    let answer = reply.json();
    handle_turn_response(reply.status, &answer, session, provider, contact, log_text.unwrap_or(&session.id))
}

/// Usage, history, cost and the MEMORY guard of one finished daemon answer; the background poll runs the same code.
pub fn handle_turn_response(
    status: u16,
    answer: &Value,
    session: &AiChatSession,
    provider: &str,
    contact: bool,
    log_text: &str,
) -> Result<TurnOutcome, TurnFailure> {
    if status >= 400 {
        SettingsStore::add_cost(answer.get("cost_usd").and_then(Value::as_f64).unwrap_or(0.0), contact);
    }
    if contact && matches!(status, 404 | 405) {
        return Err(TurnFailure::Validation(
            "aichatd has no isolated-messages route yet — the contact path is closed until the daemon is updated.".into(),
        ));
    }
    if status >= 400 {
        let error = answer.get("error").and_then(Value::as_str).unwrap_or("");
        let code = answer.get("code").and_then(Value::as_str).unwrap_or("");
        return Err(TurnFailure::Validation(describe_daemon_error(error, provider, code)));
    }

    let outcome = TurnOutcome {
        reply: answer.get("reply").and_then(Value::as_str).unwrap_or("").to_string(),
        input_tokens: answer.pointer("/usage/input_tokens").and_then(Value::as_u64).unwrap_or(0),
        output_tokens: answer.pointer("/usage/output_tokens").and_then(Value::as_u64).unwrap_or(0),
        cost_usd: answer.get("cost_usd").and_then(Value::as_f64).unwrap_or(0.0),
    };
    record(session, &outcome, answer.get("resume_handle").and_then(Value::as_str), contact, log_text);
    Ok(outcome)
}

fn record(session: &AiChatSession, outcome: &TurnOutcome, handle: Option<&str>, contact: bool, log_text: &str) {
    if let Err(e) = SessionStore::record_usage(session, outcome.cost_usd, handle) {
        host().log_error(&format!("ai-chat: usage not recorded: {e}"));
    }
    SettingsStore::add_cost(outcome.cost_usd, contact);
    if !contact {
        SessionStore::log_turn(&session.id, log_text, &outcome.reply);
    }
}
