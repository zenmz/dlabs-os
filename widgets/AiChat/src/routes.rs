//! HTTP Routes and Handlers for AiChat widget.

use dlabs_plugin_sdk::capabilities::http_client;
use dlabs_plugin_sdk::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::confirmations::ConfirmationsStore;
use crate::peer_review::PeerReview;
use crate::recall::RecallQuery;
use crate::session::{ScopeBindError, SessionStore};
use crate::settings::{EFFORT_LEVELS, SettingsStore};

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
    router.get("/:session/state", handle_session_state);
    router.post("/:session/message", handle_send_message);
}

// ==========================================
// MODELS & COMMANDS
// ==========================================

fn handle_models(_req: Request) -> Result<Response, ApiError> {
    let cfg = SettingsStore::get_config();
    let models = vec![
        json!({
            "id": "claude-3-5-sonnet-20241022",
            "name": "Claude 3.5 Sonnet",
            "desc": "Most intelligent model",
            "efforts": ["low", "medium", "high"],
        }),
        json!({
            "id": "claude-3-5-haiku-20241022",
            "name": "Claude 3.5 Haiku",
            "desc": "Fastest model",
            "efforts": ["low", "medium"],
        }),
        json!({
            "id": "claude-3-opus-20240229",
            "name": "Claude 3 Opus",
            "desc": "Complex analysis and reasoning",
            "efforts": [],
        }),
    ];

    Ok(Response::json(&json!({
        "models": models,
        "default_model": cfg.default_model,
        "efforts": EFFORT_LEVELS,
    })))
}

fn handle_commands(_req: Request) -> Result<Response, ApiError> {
    let commands = vec![
        json!({
            "id": "context",
            "name": "context",
            "desc": "Show context window usage of this session",
            "source": "Built-in",
        }),
        json!({
            "id": "cost",
            "name": "cost",
            "desc": "Show subscription quota/limit usage",
            "source": "Built-in",
        }),
    ];

    Ok(Response::json(&json!({ "commands": commands })))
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

fn handle_settings_get(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&SettingsStore::payload()))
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
    let payload: SettingsUpdatePayload = req.json()
        .map_err(|e| ApiError::unprocessable("validation", e.to_string()))?;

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
        cfg.default_provider = p;
    }
    if let Some(m) = payload.default_model {
        cfg.default_model = m;
    }
    if let Some(sm) = payload.system_message {
        cfg.system_message = sm;
    }

    SettingsStore::update_config(&cfg)
        .map_err(|e| ApiError::internal("settings", e))?;

    Ok(Response::json(&SettingsStore::payload()))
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
    Ok(Response::json(&json!({ "peer_data": peer_data })))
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

    // 1. Anti-flood rate limit
    if let Err(wait_sec) = SettingsStore::check_rate_limit(session_id, cfg.rate_per_minute) {
        return Err(ApiError::new(
            429,
            "rate_limit",
            format!("Too many messages — wait {wait_sec} seconds and try again."),
        ));
    }

    // 2. Daily cost cap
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

    // 3. Bind scope
    let requested_scope = payload.scope.as_ref();
    let _bound_scope = match SessionStore::bind_scope(session_id, requested_scope) {
        Ok(s) => s,
        Err(ScopeBindError::Conflict) => {
            return Err(ApiError::unprocessable(
                "scope",
                "This chat belongs to another app or project. Start a new chat there.",
            ));
        }
        Err(ScopeBindError::DatabaseError(e)) => return Err(ApiError::internal("db", e)),
    };

    // 4. Check if scope carries peer content
    if let Some(sc) = requested_scope
        && (sc.get("peer_content").and_then(Value::as_bool).unwrap_or(false)
            || sc.get("focus").and_then(|f| f.get("peer_content")).and_then(Value::as_bool).unwrap_or(false))
    {
        let _ = SessionStore::mark_peer_data(session_id);
    }

    // 5. Snapshot files for peer review
    let before_files = PeerReview::snapshot();

    // 6. Invoke core agent runtime or mock fallback
    let agent_url = format!("http://127.0.0.1:3037/v1/sessions/{session_id}/messages");
    let agent_body = json!({
        "text": text,
        "started": true,
        "model": payload.model.or(Some(cfg.default_model)),
        "effort": payload.effort,
    });
    let agent_body_bytes = serde_json::to_vec(&agent_body).unwrap_or_default();

    let (reply, in_tokens, out_tokens, cost_usd) = match http_client::send(
        "POST",
        &agent_url,
        &[("content-type", "application/json")],
        Some(&agent_body_bytes),
    ) {
        Ok(resp) if resp.status == 200 => {
            if let Ok(val) = resp.body_json::<Value>() {
                let r = val.get("reply").and_then(Value::as_str).unwrap_or("").to_string();
                let cost = val.get("cost_usd").and_then(Value::as_f64).unwrap_or(0.001);
                let in_t = val.get("usage").and_then(|u| u.get("input_tokens")).and_then(Value::as_u64).unwrap_or(10);
                let out_t = val.get("usage").and_then(|u| u.get("output_tokens")).and_then(Value::as_u64).unwrap_or(20);
                (r, in_t, out_t, cost)
            } else {
                let r = format!("Assistant response to: {text}");
                (r, 15, 25, 0.001)
            }
        }
        _ => {
            // In-process mock response when external agent daemon is not listening
            let r = format!("Assistant response to: {text}");
            let in_t = (text.len() as u64 / 4).max(5);
            let out_t = (r.len() as u64 / 4).max(5);
            (r, in_t, out_t, 0.001)
        }
    };

    // 7. Guard peer review files
    PeerReview::guard(&before_files);

    // 8. Record turn
    SessionStore::record_turn(session_id, &text, &reply, cost_usd)
        .map_err(|e| ApiError::internal("db", e))?;

    // 9. Accumulate cost
    SettingsStore::add_cost(cost_usd);

    let has_peer_data = SessionStore::has_peer_data(session_id);

    Ok(Response::json(&json!({
        "reply": reply,
        "usage": {
            "input_tokens": in_tokens,
            "output_tokens": out_tokens,
        },
        "peer_data": has_peer_data,
    })))
}
