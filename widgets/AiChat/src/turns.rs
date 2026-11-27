//! Owner turns kept in `ai_chat_turns`: the request starts one, the panel polls it, the daemon calls back when done.
//!
//! The guest HTTP capability times out after 30 s, so the reply must outlive the request that started it.

use crate::host::host;
use crate::peer_review::PeerReview;
use crate::service::{self, TurnFailure, handle_turn_response, kernel_port};
use crate::session::SessionStore;
use crate::settings::{SettingsStore, known_provider};
use crate::support::now_ts;
use serde_json::{Map, Value, json};
use uuid::Uuid;

const COLUMNS: &str = "json_object('id', id, 'session_id', session_id, 'provider', provider, 'status', status, \
    'text', text, 'review_before', review_before, 'reply', reply, 'usage', usage, 'cost_usd', cost_usd, \
    'error', error, 'peer_data', peer_data, 'finished_at', finished_at, 'created_at', created_at, 'updated_at', updated_at) AS j";

const OLD_TURN_DAYS: i64 = 7;
const LOST_TURN_GRACE: u64 = 120;

/// HTTP status of a turn that answers before the daemon did; the panel reads the same shape as a reply.
pub fn present(row: &Value) -> Value {
    let s = |k: &str| row.get(k).and_then(Value::as_str).map(str::to_string);
    let status = s("status").unwrap_or_else(|| "running".into());
    let done = status == "done";
    let mut out = Map::new();
    out.insert("turn_id".into(), json!(s("id").unwrap_or_default()));
    // `closing` is the bookkeeping step; the client still sees a running turn.
    out.insert("status".into(), json!(if status == "closing" { "running".to_string() } else { status.clone() }));
    if done {
        if let Some(reply) = s("reply") {
            out.insert("reply".into(), json!(reply));
        }
        if let Some(usage) = s("usage").and_then(|u| serde_json::from_str::<Value>(&u).ok()) {
            out.insert("usage".into(), usage);
        }
        if let Some(cost) = row.get("cost_usd").and_then(Value::as_f64) {
            out.insert("cost_usd".into(), json!(cost));
        }
    }
    if let Some(error) = s("error").filter(|e| !e.is_empty()) {
        out.insert("message".into(), json!(error));
    }
    out.insert("peer_data".into(), json!(row.get("peer_data").and_then(Value::as_i64).unwrap_or(0) != 0));
    Value::Object(out)
}

fn load(id: &str, session_id: Option<&str>) -> Option<Value> {
    let (sql, params): (String, Vec<&str>) = match session_id {
        Some(session) => (
            format!("SELECT {COLUMNS} FROM ai_chat_turns WHERE id = ? AND session_id = ?"),
            vec![id, session],
        ),
        None => (format!("SELECT {COLUMNS} FROM ai_chat_turns WHERE id = ?"), vec![id]),
    };
    host().db_query(&sql, &params).ok().and_then(|rows| rows.into_iter().next())
}

/// A turn read by id, only through its own chat.
pub fn find(id: &str, session_id: &str) -> Option<Value> {
    load(id, Some(session_id))
}

/// The callback carries no session; the row itself is the only key.
pub fn find_by_id(id: &str) -> Option<Value> {
    load(id, None)
}

pub fn callback_url(id: &str) -> String {
    format!("http://127.0.0.1:{}/api/ai-chat/turns/{id}/done", kernel_port("core", 5758))
}

fn prune_old_turns() {
    let cutoff = (host().now() - chrono::Duration::days(OLD_TURN_DAYS)).format(crate::support::TS).to_string();
    if let Err(e) = host().db_execute(
        "DELETE FROM ai_chat_turns WHERE status IN ('done', 'failed') AND updated_at < ?",
        &[&cutoff],
    ) {
        host().log_warning(&format!("ai-chat: old turns not pruned: {e}"));
    }
}

/// Starts the turn: 202 with a running row, or the finished reply when the daemon answered at once.
pub fn start_message(
    session_id: &str,
    text: &str,
    model: Option<String>,
    effort: Option<&str>,
    scope_context: Option<&str>,
) -> Result<Value, TurnFailure> {
    let cfg = SettingsStore::get_config();
    let session = service::prepare_turn(&cfg, session_id)?;
    let provider = known_provider(&session.provider);
    let model = model.or_else(|| Some(cfg.provider(provider).default_model)).filter(|m| !m.is_empty());
    let fields = service::owner_turn_fields(&cfg, session_id, model, effort);

    prune_old_turns();

    let peer_data = SessionStore::has_peer_data(session_id);
    let before = (!peer_data).then(PeerReview::snapshot);
    let id = Uuid::new_v4().to_string();
    let now = now_ts();
    host().db_execute(
        "INSERT INTO ai_chat_turns (id, session_id, provider, status, text, review_before, peer_data, created_at, updated_at) \
         VALUES (?, ?, ?, 'running', ?, ?, ?, ?, ?)",
        &[
            &id,
            session_id,
            provider,
            text,
            &before.as_ref().map(|s| serde_json::to_string(s).unwrap_or_default()).unwrap_or_default(),
            if peer_data { "1" } else { "0" },
            &now,
            &now,
        ],
    )
    .map_err(|e| TurnFailure::Validation(e.to_string()))?;

    let mut body = service::turn_body(&session, provider, &service::with_scope(text, scope_context), fields);
    body.insert("turn_id".into(), json!(id));
    body.insert("callback_url".into(), json!(callback_url(&id)));
    let payload = Value::Object(body).to_string();
    let url = format!("{}/v1/sessions/{}/turns", service::aichatd_base(), session.agent_session_id);

    let reply = match host().http("POST", &url, &[("content-type", "application/json"), ("accept", "application/json")], Some(payload.as_bytes())) {
        Ok(reply) => reply,
        Err(_) => {
            let _ = host().db_execute("DELETE FROM ai_chat_turns WHERE id = ?", &[&id]);
            return Err(TurnFailure::Validation(
                "aichatd is unreachable — make sure the agent runtime is running.".into(),
            ));
        }
    };
    let answer = reply.json();
    if reply.status != 202 {
        return Ok(close_turn(&id, reply.status, &answer));
    }
    Ok(json!({ "turn_id": id, "status": "running", "peer_data": SessionStore::has_peer_data(session_id) }))
}

/// Polls the daemon while a turn runs; a lost turn fails instead of hanging forever.
pub fn turn_status(row: Value) -> Value {
    let status = row.get("status").and_then(Value::as_str).unwrap_or("running");
    if status != "running" {
        return present(&row);
    }
    let id = row.get("id").and_then(Value::as_str).unwrap_or_default();
    let cfg = SettingsStore::get_config();
    let url = format!("{}/v1/turns/{id}", service::aichatd_base());

    let reply = match host().http("GET", &url, &[("accept", "application/json")], None) {
        Ok(reply) => reply,
        Err(_) => {
            if turn_age_seconds(&row) > cfg.timeout + LOST_TURN_GRACE {
                return close_failed(id, "aichatd stopped answering during this reply. Send the message again.");
            }
            return present(&row);
        }
    };
    if reply.status == 404 {
        return close_failed(id, "aichatd restarted during this reply. Send the message again.");
    }
    let answer = reply.json();
    if !(200..300).contains(&reply.status) || answer.get("status").and_then(Value::as_str) != Some("done") {
        return present(&row);
    }
    let http_status = answer.get("http_status").and_then(Value::as_u64).unwrap_or(200) as u16;
    let body = answer.get("body").cloned().unwrap_or(Value::Null);
    close_turn(id, http_status, &body)
}

fn turn_age_seconds(row: &Value) -> u64 {
    let created = row.get("created_at").and_then(Value::as_str).unwrap_or_default();
    chrono::DateTime::parse_from_rfc3339(created)
        .map(|at| (host().now() - at.with_timezone(&chrono::Utc)).num_seconds().max(0) as u64)
        .unwrap_or(0)
}

/// The daemon never delivered an answer: the row fails with a readable message and nothing is booked.
fn close_failed(id: &str, message: &str) -> Value {
    let claimed = host()
        .db_execute(
            "UPDATE ai_chat_turns SET status = 'closing', updated_at = ? WHERE id = ? AND status = 'running'",
            &[&now_ts(), id],
        )
        .unwrap_or(0);
    if claimed == 0 {
        return load(id, None).map(|row| present(&row)).unwrap_or(Value::Null);
    }
    let now = now_ts();
    let _ = host().db_execute(
        "UPDATE ai_chat_turns SET status = 'failed', error = ?, review_before = NULL, peer_data = ?, finished_at = ?, updated_at = ? WHERE id = ?",
        &[
            message,
            if load(id, None).and_then(|r| r.get("session_id").and_then(Value::as_str).map(str::to_string))
                .is_some_and(|s| SessionStore::has_peer_data(&s))
            {
                "1"
            } else {
                "0"
            },
            &now,
            &now,
            id,
        ],
    );
    load(id, None).map(|row| present(&row)).unwrap_or(Value::Null)
}

/// Applies one answer exactly once: the claim decides, a second caller only reads.
pub fn close_turn(id: &str, http_status: u16, body: &Value) -> Value {
    let claimed = host()
        .db_execute(
            "UPDATE ai_chat_turns SET status = 'closing', updated_at = ? WHERE id = ? AND status = 'running'",
            &[&now_ts(), id],
        )
        .unwrap_or(0);
    let Some(row) = load(id, None) else {
        return json!({ "turn_id": id, "status": "failed", "message": "Unknown reply." });
    };
    if claimed == 0 {
        // Another poll (or the callback) finished it first.
        return present(&row);
    }

    let session_id = row.get("session_id").and_then(Value::as_str).unwrap_or_default().to_string();
    let text = row.get("text").and_then(Value::as_str).unwrap_or_default().to_string();
    let provider = known_provider(row.get("provider").and_then(Value::as_str).unwrap_or("claude"));
    let session = match SessionStore::first_or_create(&session_id, provider) {
        Ok(session) => session,
        Err(e) => {
            let _ = host().db_execute(
                "UPDATE ai_chat_turns SET status = 'failed', error = ?, finished_at = ?, updated_at = ? WHERE id = ?",
                &[&e, &now_ts(), &now_ts(), id],
            );
            return load(id, None).map(|row| present(&row)).unwrap_or(Value::Null);
        }
    };

    let outcome = handle_turn_response(http_status, &body.clone(), &session, provider, false, &text);
    let now = now_ts();
    let peer_data = if SessionStore::has_peer_data(&session_id) { "1" } else { "0" };
    let _ = host().db_execute(
        "UPDATE ai_chat_turns SET status = ?, reply = ?, usage = ?, cost_usd = ?, error = ?, peer_data = ?, \
         review_before = NULL, finished_at = ?, updated_at = ? WHERE id = ?",
        &[
            if outcome.is_ok() { "done" } else { "failed" },
            &outcome.as_ref().map(|o| o.reply.clone()).unwrap_or_default(),
            &outcome
                .as_ref()
                .map(|o| json!({ "input_tokens": o.input_tokens, "output_tokens": o.output_tokens }).to_string())
                .unwrap_or_default(),
            &outcome.as_ref().map(|o| o.cost_usd.to_string()).unwrap_or_default(),
            outcome.as_ref().err().map(TurnFailure::message).unwrap_or_default(),
            peer_data,
            &now,
            &now,
            id,
        ],
    );

    // MEMORY writes of a turn that brought member data in are restored to the pre-turn snapshot.
    if let Some(before) = row.get("review_before").and_then(Value::as_str).filter(|b| !b.is_empty())
        && SessionStore::has_peer_data(&session_id)
        && let Ok(before) = serde_json::from_str::<std::collections::HashMap<String, Option<String>>>(before)
    {
        PeerReview::guard(&before);
    }

    load(id, None).map(|row| present(&row)).unwrap_or(Value::Null)
}

/// The chat's running turn, polled; used to refuse a second send.
pub fn busy_turn(session_id: &str) -> Option<Value> {
    let rows = host()
        .db_query(
            &format!("SELECT {COLUMNS} FROM ai_chat_turns WHERE session_id = ? AND status = 'running' ORDER BY created_at"),
            &[session_id],
        )
        .ok()?;
    for row in rows {
        let status = turn_status(row);
        if status.get("status").and_then(Value::as_str) == Some("running") {
            return Some(status);
        }
    }
    None
}
