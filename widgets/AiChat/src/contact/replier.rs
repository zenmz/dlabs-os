//! HUMAN→AI path: a contact's DChat messages are queued and answered by the assistant with one reply per burst (`origin: ai_proxy`).

use super::{agent_query, conversation, delegate, filter, pending, progress};
use crate::host::host;
use crate::service::{self, TurnFailure};
use crate::support::{cache_forget, cache_put_new};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const INBOUND_EVENT: &str = "p2p.inbound";
pub const REPLY_JOB: &str = "contact-reply";

const QUIET_SECONDS: i64 = 5;
// Mode "always" while the owner is present: they get the first chance to reply.
const OWNER_PRESENT_SECONDS: i64 = 60;
const MAX_WAIT_SECONDS: i64 = 90;
const LOCK_SECONDS: u64 = 900;
const LOCK_RETRY_SECONDS: u64 = 5;

struct Inbound {
    topic: String,
    author: String,
    ts: i64,
    value: Value,
}

/// `change` frames of the doc, or `mailbox` frames drained before the doc folds them in.
fn inbound(frame: &Value) -> Option<Inbound> {
    match frame.get("type").and_then(Value::as_str) {
        Some("change") => {
            let (author, ts) = filter::parse_key(frame.get("key").and_then(Value::as_str).unwrap_or(""))?;
            let value = filter::decode(frame.get("value")?);
            value.is_object().then(|| Inbound { topic: frame.get("topic").and_then(Value::as_str).unwrap_or("").to_string(), author, ts, value })
        }
        Some("mailbox") => {
            if frame.get("app").and_then(Value::as_str) != Some("dchat") || frame.get("msg_type").and_then(Value::as_str) != Some("msg") {
                return None;
            }
            let message = filter::decode(frame.get("payload")?);
            let topic = message.get("topic").and_then(Value::as_str)?.to_string();
            let author = message.get("author").and_then(Value::as_str)?.to_string();
            let ts = message.get("ts").and_then(Value::as_i64)?;
            // `author` is written by the sender; only the endpoint verified by the node counts.
            (frame.get("sender").and_then(Value::as_str) == Some(author.as_str())).then_some(Inbound { topic, author, ts, value: message })
        }
        _ => None,
    }
}

pub(crate) fn known_contact(endpoint_id: &str) -> bool {
    if endpoint_id.is_empty() {
        return false;
    }
    match host().p2p_contacts() {
        Ok(contacts) => contacts.iter().any(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(endpoint_id)),
        Err(e) => {
            host().log_warning(&format!("ai-chat: contact directory unreadable, contact message dropped: {e}"));
            false
        }
    }
}

/// `p2p.inbound` handler: queues a contact's message for one assistant reply when the owner's mode allows it, and
/// hands legacy `dagent` queries to `agent_query`.
pub fn handle_inbound(payload_json: &str) -> Result<(), String> {
    let Ok(frame) = serde_json::from_str::<Value>(payload_json) else { return Ok(()) };
    if frame.get("app").and_then(Value::as_str) == Some(agent_query::APP) {
        return agent_query::handle_inbound(&frame);
    }
    let Some(msg) = inbound(&frame) else { return Ok(()) };
    // `ai_proxy`: two assistants must not answer each other forever.
    let from_assistant = msg.value.get("origin").and_then(Value::as_str) == Some("ai_proxy");
    if msg.topic.is_empty()
        || !filter::is_fresh(msg.ts, host().now().timestamp())
        || from_assistant
        || filter::is_truthy(&msg.value, "edited")
        || filter::text(&msg.value).is_none()
        || !delegate::enabled()
    {
        return Ok(());
    }
    queue(&msg.topic, &msg.author, msg.ts);
    Ok(())
}

fn queue(topic: &str, author: &str, ts: i64) {
    let self_id = host().p2p_identity();
    if author == self_id || !filter::is_direct_topic(topic, &self_id, author) {
        return;
    }
    // Claimed before the mode check, so a message seen while the owner was present is not answered later.
    if !pending::claim(topic, author, ts) || !delegate::may_answer() || !known_contact(author) {
        return;
    }
    if !pending::push(topic, author, ts) {
        return;
    }
    if let Err(e) = launch(topic, now_seconds()) {
        pending::unschedule(topic);
        host().log_error(&format!("ai-chat: contact reply not scheduled: {e}"));
    }
}

fn now_seconds() -> i64 {
    host().now().timestamp()
}

fn launch(topic: &str, first_at: i64) -> Result<(), String> {
    launch_after(topic, first_at, None)
}

fn launch_after(topic: &str, first_at: i64, delay: Option<u64>) -> Result<(), String> {
    host().enqueue(REPLY_JOB, &json!({"topic": topic, "first_at": first_at}).to_string(), delay).map(|_| ())
}

/// `contact-reply` job: waits for the burst to go quiet, then answers the waiting messages of one conversation once.
/// Waiting re-schedules the job instead of sleeping, so a slow burst never holds a worker.
pub fn run_job(payload_json: &str) -> Result<String, String> {
    let payload: Value = serde_json::from_str(payload_json).map_err(|e| e.to_string())?;
    let topic = payload.get("topic").and_then(Value::as_str).filter(|t| !t.is_empty()).ok_or("contact-reply needs a topic")?;
    let now = now_seconds();
    let first_at = payload.get("first_at").and_then(Value::as_i64).unwrap_or(now);

    // One answer at a time per conversation; a runner started meanwhile waits for its turn.
    let lock = format!("ai-chat:proxy-run:{topic}");
    if !cache_put_new(&lock, &Value::Bool(true), Some(LOCK_SECONDS)) {
        launch_after(topic, first_at, Some(LOCK_RETRY_SECONDS))?;
        return Ok("locked".into());
    }
    let outcome = answer_when_quiet(topic, first_at, now);
    cache_forget(&lock);
    outcome
}

fn answer_when_quiet(topic: &str, first_at: i64, now: i64) -> Result<String, String> {
    let quiet = if delegate::is_away() { QUIET_SECONDS } else { OWNER_PRESENT_SECONDS };
    let since_push = host().now().timestamp_millis() as f64 / 1000.0 - pending::last_push_at(topic);
    let waited = now - first_at;
    if since_push < quiet as f64 && waited < MAX_WAIT_SECONDS {
        let wait = (quiet as f64 - since_push).ceil().max(1.0) as i64;
        launch_after(topic, first_at, Some(wait.min(MAX_WAIT_SECONDS - waited).max(1) as u64))?;
        return Ok("waiting".into());
    }
    let Some((author, timestamps)) = pending::pull(topic) else { return Ok("nothing".into()) };
    Ok(if reply(topic, &author, &timestamps) { "answered" } else { "skipped" }.into())
}

/// Answers one burst of DChat messages from a contact with a single reply.
pub fn reply(topic: &str, author: &str, timestamps: &[i64]) -> bool {
    let h = host();
    let self_id = h.p2p_identity();
    if !filter::is_direct_topic(topic, &self_id, author) {
        return false;
    }
    let _ = h.p2p_doc_set_key(topic, author);

    let Some(entries) = answerable_entries(topic, &self_id, author, timestamps) else { return false };
    let prompt = conversation::prompt(&entries, &self_id, author, &contact_name(author), &delegate::timezone(), &progress::for_contact(author));
    let answer = match service::answer_dchat(topic, &prompt, &system_prompt()) {
        Ok(text) => text.trim().to_string(),
        Err(TurnFailure::Refused(_)) => return false,
        Err(TurnFailure::Validation(e)) => {
            h.log_warning(&format!("ai-chat: DChat proxy unanswered: {e}"));
            return false;
        }
    };

    // The answer takes seconds: the owner may have replied or come back, or the message may be gone by now.
    if answer.is_empty() || answerable_entries(topic, &self_id, author, timestamps).is_none() {
        return false;
    }
    let key = format!("msg:{self_id}:{}", h.now().timestamp_millis());
    match h.p2p_doc_put(topic, &key, &json!({"text": answer, "origin": "ai_proxy"}).to_string()) {
        Ok(()) => true,
        Err(e) => {
            h.log_warning(&format!("ai-chat: DChat proxy reply not sent: {e}"));
            false
        }
    }
}

pub fn system_prompt() -> String {
    let persona = include_str!("../../resources/dchat-persona.md").trim();
    let about = delegate::about();
    let timezone = delegate::timezone();
    let now = host().now();
    let local = match timezone.parse::<chrono_tz::Tz>() {
        Ok(tz) => now.with_timezone(&tz).format("%A %Y-%m-%d %H:%M").to_string(),
        Err(_) => now.format("%A %Y-%m-%d %H:%M").to_string(),
    };
    let about = if about.is_empty() { "(nothing yet)".to_string() } else { about };
    format!("{persona}\n\n## What the owner lets you say\n{about}\n\n## Now\n{local} ({timezone})")
}

fn contact_name(author: &str) -> String {
    // the name only makes the reply friendlier
    host()
        .p2p_contacts()
        .ok()
        .and_then(|contacts| {
            contacts
                .iter()
                .find(|c| c.get("endpoint_id").and_then(Value::as_str) == Some(author))
                .and_then(|c| c.get("name").and_then(Value::as_str).map(str::to_string))
        })
        .unwrap_or_default()
}

/// Doc entries when at least one waiting message is newer than the owner's last own message, else None.
fn answerable_entries(topic: &str, self_id: &str, author: &str, timestamps: &[i64]) -> Option<BTreeMap<String, String>> {
    if timestamps.is_empty() || !delegate::may_answer() {
        return None;
    }
    let entries = match host().p2p_doc_entries(topic) {
        Ok(entries) => entries,
        Err(e) => {
            host().log_warning(&format!("ai-chat: DChat proxy could not read the conversation: {e}"));
            return None;
        }
    };
    let owner_replied_at = entries
        .iter()
        .filter_map(|(key, raw)| {
            let (from, ts) = filter::parse_key(key)?;
            let decoded = filter::decode(&Value::String(raw.clone()));
            (from == self_id && decoded.get("origin").and_then(Value::as_str) != Some("ai_proxy")).then_some(ts)
        })
        .max()
        .unwrap_or(0);
    let answerable = timestamps.iter().any(|ts| {
        *ts >= owner_replied_at
            && !entries.contains_key(&format!("del:{author}:{ts}"))
            && entries.get(&format!("msg:{author}:{ts}")).is_some_and(|raw| filter::text(&Value::String(raw.clone())).is_some())
    });
    answerable.then_some(entries)
}
