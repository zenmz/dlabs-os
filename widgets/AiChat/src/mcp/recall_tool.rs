//! `recall`: searches old owner conversations; SQL narrows candidates per token, the ranking happens here.

use super::{Chat, READ_ONLY, int_arg, parse_args, text_arg};
use crate::host::host;
use crate::recall::RecallQuery;
use crate::support::{TS, parse_ts};
use dlabs_plugin_sdk::prelude::Package;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const NAME: &str = "recall";
const DESCRIPTION: &str = "Search OLD conversations with the user by keyword (across all chat sessions, not just this one). Every word you send must appear in the same message, so send 2-3 topic keywords (not a long sentence); use \"quotes\" for exact phrases. Use when the user refers to something \"we discussed yesterday/earlier\" that is not in the current conversation.";

const LIMIT_DEFAULT: i64 = 5;
const LIMIT_MAX: i64 = 20;
/// Max results from one session, so a long chat cannot eat the whole quota.
const PER_SESSION_CAP: usize = 2;
const CANDIDATE_LIMIT: usize = 200;

const COLUMNS: &str = "json_object('id', id, 'session_id', session_id, 'role', role, 'content', content, 'created_at', created_at) AS j";

pub fn register(package: Package) -> Package {
    let schema = json!({
        "type": "object",
        "properties": {
            "query": {
                "type": "string",
                "description": "Keywords to search for in old messages. All words must appear in the same message; use \"quotes\" for exact phrases."
            },
            "limit": { "type": "integer", "description": "Maximum number of results (default 5, max 20)." }
        },
        "required": ["query"]
    });
    package.mcp_tool_annotated(NAME, DESCRIPTION, schema.to_string(), READ_ONLY, |raw| Ok(recall(&parse_args(raw))))
}

#[derive(Debug, Clone)]
struct Message {
    id: i64,
    session_id: String,
    role: String,
    content: String,
    created_at: String,
}

impl Message {
    fn from_row(row: &Value) -> Self {
        let s = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Self {
            id: row.get("id").and_then(Value::as_i64).unwrap_or_default(),
            session_id: s("session_id"),
            role: s("role"),
            content: s("content"),
            created_at: s("created_at"),
        }
    }

    fn speaker(&self) -> &'static str {
        if self.role == "user" { "User" } else { "Assistant" }
    }
}

fn candidates(tokens: &[String], strict: bool) -> Vec<Message> {
    let clause = vec!["content LIKE ?"; tokens.len()].join(if strict { " AND " } else { " OR " });
    let patterns: Vec<String> = tokens.iter().map(|t| format!("%{t}%")).collect();
    let params: Vec<&str> = patterns.iter().map(String::as_str).collect();
    // contact transcripts are not chats with the owner and their content is contact-controlled
    let sql = format!(
        "SELECT {COLUMNS} FROM ai_chat_messages WHERE session_id NOT LIKE 'p2p-%' AND ({clause}) ORDER BY id DESC LIMIT {CANDIDATE_LIMIT}"
    );
    host().db_query(&sql, &params).unwrap_or_default().iter().map(Message::from_row).collect()
}

/// One neighbouring message of the same session: the question before an answer, the answer after a question.
fn neighbour(m: &Message) -> Option<Message> {
    let id = m.id.to_string();
    let sql = if m.role == "assistant" {
        format!("SELECT {COLUMNS} FROM ai_chat_messages WHERE session_id = ? AND id < ? ORDER BY id DESC LIMIT 1")
    } else {
        format!("SELECT {COLUMNS} FROM ai_chat_messages WHERE session_id = ? AND id > ? ORDER BY id ASC LIMIT 1")
    };
    host().db_query(&sql, &[&m.session_id, &id]).ok()?.first().map(Message::from_row)
}

/// Carbon `diffForHumans()` for a past moment.
fn relative(created_at: &str) -> String {
    let Some(then) = parse_ts(created_at) else { return String::new() };
    let secs = (host().now() - then).num_seconds().max(0);
    let (n, unit) = match secs {
        s if s < 60 => (s.max(1), "second"),
        s if s < 3600 => (s / 60, "minute"),
        s if s < 86_400 => (s / 3600, "hour"),
        s if s < 7 * 86_400 => (s / 86_400, "day"),
        s if s < 30 * 86_400 => (s / (7 * 86_400), "week"),
        s if s < 365 * 86_400 => (s / (30 * 86_400), "month"),
        s => (s / (365 * 86_400), "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

fn render(m: &Message, near: Option<&Message>, tokens: &[String]) -> String {
    let time = parse_ts(&m.created_at).map(|t| t.format(TS).to_string()).unwrap_or_else(|| m.created_at.clone());
    let mut text = format!(
        "[{time} · {} · session {} · {}]\n{}",
        relative(&m.created_at),
        m.session_id,
        m.speaker(),
        RecallQuery::snippet(&m.content, tokens, 120)
    );
    if let Some(n) = near {
        let direction = if n.id < m.id { "previous" } else { "next" };
        text.push_str(&format!("\n  ↳ {direction} ({}): {}", n.speaker(), RecallQuery::snippet(&n.content, tokens, 80)));
    }
    text
}

pub fn recall_with(chat: &Chat, args: &Value) -> String {
    let tokens = RecallQuery::tokens(&text_arg(args, "query"));
    if tokens.is_empty() {
        return "Empty query — send at least one keyword (2 letters or more).".into();
    }
    let limit = match int_arg(args, "limit") {
        None | Some(0) => LIMIT_DEFAULT,
        Some(n) => n,
    }
    .clamp(1, LIMIT_MAX) as usize;

    // every token must match, so far-apart words in one message are found
    let mut rows = candidates(&tokens, true);
    let mut loose = false;
    if rows.is_empty() && tokens.len() > 1 {
        // a loose fallback must be flagged, or the assistant answers with unearned confidence
        rows = candidates(&tokens, false);
        loose = true;
    }
    let nothing = || format!("No old conversation matches '{}'.", tokens.join(" "));
    if rows.is_empty() {
        return nothing();
    }

    let now = host().now();
    let mut ranked: Vec<(f64, Message)> = rows
        .into_iter()
        .map(|m| {
            let age = parse_ts(&m.created_at).map(|t| (now - t).num_days()).unwrap_or(0);
            (RecallQuery::score(&m.content, &m.role, &tokens, age), m)
        })
        .filter(|(score, _)| *score > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));

    // one by one: the per-session cap and skipping already shown neighbours depend on each other
    let mut selected: Vec<(Message, Option<Message>)> = Vec::new();
    let mut per_session: HashMap<String, usize> = HashMap::new();
    let mut covered: Vec<i64> = Vec::new();
    for (_, m) in ranked {
        if selected.len() >= limit {
            break;
        }
        if covered.contains(&m.id) || per_session.get(&m.session_id).copied().unwrap_or(0) >= PER_SESSION_CAP {
            continue;
        }
        let near = neighbour(&m);
        *per_session.entry(m.session_id.clone()).or_default() += 1;
        covered.push(m.id);
        if let Some(n) = &near {
            covered.push(n.id);
        }
        selected.push((m, near));
    }
    if selected.is_empty() {
        return nothing();
    }

    // an old chat that held member data passes that text on to this one
    let mut sessions: Vec<&str> = selected.iter().map(|(m, _)| m.session_id.as_str()).collect();
    sessions.sort_unstable();
    sessions.dedup();
    let marked = sessions.iter().any(|s| {
        host()
            .db_query("SELECT json_object('id', id) AS j FROM ai_chat_sessions WHERE id = ? AND peer_data_at IS NOT NULL", &[s])
            .is_ok_and(|rows| !rows.is_empty())
    });
    if marked {
        chat.mark_tainted();
    }

    let block: Vec<String> = selected.iter().map(|(m, near)| render(m, near.as_ref(), &tokens)).collect();
    let head = if loose {
        "No message contains ALL those words. These contain only some — treat them as a weak hint, not an answer:\n\n"
    } else {
        ""
    };
    format!("{head}{}", block.join("\n\n"))
}

fn recall(args: &Value) -> String {
    recall_with(&Chat::from_args(args), args)
}
