//! Agent mesh proposals the owner confirms before they run (`AgentConfirmations`): approval sends exactly what the
//! owner saw through the core mesh SDK.

use crate::contact::mesh::call;
use crate::host::host;
use serde_json::{Value, json};

pub const TTL_HOURS: i64 = 24;
pub const ARGS_MAX_BYTES: usize = 16384;
/// A `running` row older than one model turn can take (plus margin) was left by a crash.
pub const RUNNING_STALE_SECS: i64 = 15 * 60;
pub const KINDS: [&str; 4] = ["action", "read_question", "thread_ask", "thread_open"];

const ROW: &str = "json_object('id', id, 'kind', kind, 'question', question, 'thread_id', thread_id, 'target', target, 'peer', peer,
    'capability', capability, 'project_ref', project_ref, 'args', args, 'summary', summary, 'status', status, 'corr_id', corr_id,
    'result', result, 'created_at', created_at) AS j";

pub struct ConfirmationsStore;

fn stamp(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}

fn now() -> String {
    stamp(host().now())
}

/// The row as the owner UI and tools read it.
fn present(row: &Value) -> Value {
    let decode = |k: &str| row[k].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(Value::Null);
    let created = row["created_at"].as_str().and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok());
    json!({
        "id": row["id"], "kind": row["kind"], "question": row["question"], "thread_id": row["thread_id"], "target": row["target"],
        "peer": row["peer"], "capability": row["capability"], "project_ref": decode("project_ref"), "args": decode("args"),
        "summary": row["summary"], "status": row["status"], "corr_id": row["corr_id"], "result": decode("result"),
        "created_at": created.map(|c| c.and_utc().format("%Y-%m-%dT%H:%M:%S+00:00").to_string()),
    })
}

fn find_row(id: &str) -> Result<Option<Value>, String> {
    Ok(host().db_query(&format!("SELECT {ROW} FROM ai_chat_agent_confirmations WHERE id = ?"), &[id])?.into_iter().next())
}

/// New status, plus the corr_id and result when given (others keep their stored value).
fn update(id: &str, status: &str, corr_id: Option<&str>, result: Option<&Value>) -> Result<(), String> {
    let now = now();
    host().db_execute("UPDATE ai_chat_agent_confirmations SET status = ?, updated_at = ? WHERE id = ?", &[status, &now, id])?;
    if let Some(corr_id) = corr_id {
        host().db_execute("UPDATE ai_chat_agent_confirmations SET corr_id = ? WHERE id = ?", &[corr_id, id])?;
    }
    if let Some(result) = result {
        host().db_execute("UPDATE ai_chat_agent_confirmations SET result = ? WHERE id = ?", &[&result.to_string(), id])?;
    }
    Ok(())
}

fn is_member(endpoint: &str, project: &Value) -> bool {
    call("POST", "member", Some(&json!({ "endpoint_id": endpoint, "project_ref": project }))).is_ok_and(|v| v["member"] == true)
}

/// `{status, reason?, result?}` of a core call, as upstream `resultArray()`.
fn outcome(reply: &Value) -> Value {
    let mut out = json!({ "status": reply["status"] });
    for key in ["reason", "result"] {
        if !reply[key].is_null() {
            out[key] = reply[key].clone();
        }
    }
    out
}

impl ConfirmationsStore {
    /// Stores a proposal for the owner; `Err` is the message shown to the caller.
    #[allow(clippy::too_many_arguments)]
    pub fn propose(
        peer: Option<&str>,
        capability: &str,
        project_ref: Option<&Value>,
        args: &Value,
        summary: &str,
        kind: &str,
        question: Option<&str>,
        thread_id: Option<&str>,
    ) -> Result<Value, String> {
        if args.to_string().len() > ARGS_MAX_BYTES || question.is_some_and(|q| q.len() > ARGS_MAX_BYTES) {
            return Err("The arguments or question are too large to show the owner.".into());
        }
        if !KINDS.contains(&kind) {
            return Err("Unknown confirmation kind.".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let summary = if summary.trim().is_empty() { capability } else { summary.trim() };
        let summary: String = summary.chars().take(500).collect();
        let now = now();
        let project = project_ref.map(Value::to_string);
        host().db_execute(
            "INSERT INTO ai_chat_agent_confirmations (id, kind, question, thread_id, target, peer, capability, project_ref, args, summary,
             status, created_at, updated_at) VALUES (?, ?, NULLIF(?, ''), NULLIF(?, ''), ?, NULLIF(?, ''), ?, NULLIF(?, ''), ?, ?, 'pending', ?, ?)",
            &[
                &id,
                kind,
                question.unwrap_or_default(),
                thread_id.unwrap_or_default(),
                if peer.is_some() { "peer" } else { "local" },
                peer.unwrap_or_default(),
                capability,
                project.as_deref().unwrap_or_default(),
                &args.to_string(),
                &summary,
                &now,
                &now,
            ],
        )?;
        Ok(find_row(&id)?.map(|r| present(&r)).unwrap_or(Value::Null))
    }

    /// Rows by id, plus local proposals that ran under one of `local_corr_ids`.
    pub fn find(ids: &[String], local_corr_ids: &[String]) -> Result<Vec<Value>, String> {
        let mut out = Vec::new();
        for id in ids.iter().take(50) {
            out.extend(host().db_query(&format!("SELECT {ROW} FROM ai_chat_agent_confirmations WHERE id = ?"), &[id])?);
        }
        for corr in local_corr_ids.iter().take(50) {
            let rows = host().db_query(&format!("SELECT {ROW} FROM ai_chat_agent_confirmations WHERE target = 'local' AND corr_id = ?"), &[corr])?;
            for row in rows {
                if !out.iter().any(|o| o["id"] == row["id"]) {
                    out.push(row);
                }
            }
        }
        Ok(out.iter().map(present).collect())
    }

    pub fn list_pending() -> Result<Vec<Value>, String> {
        Self::expire()?;
        let rows = host().db_query(&format!("SELECT {ROW} FROM ai_chat_agent_confirmations WHERE status = 'pending' ORDER BY created_at"), &[])?;
        Ok(rows.iter().map(present).collect())
    }

    pub fn approve(id: &str) -> Result<Option<Value>, String> {
        Self::expire()?;
        let Some(row) = Self::claim(id, "running")? else { return Ok(None) };
        let project = row["project_ref"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok());
        if row["target"] == "peer" && !project.as_ref().is_some_and(|p| is_member(row["peer"].as_str().unwrap_or_default(), p)) {
            update(id, "expired", None, Some(&json!({ "status": "rejected", "reason": "not_member" })))?;
            return Ok(find_row(id)?.map(|r| present(&r)));
        }
        match Self::run(&row, project.as_ref()) {
            Ok(reply) if reply["status"] == "unavailable" && reply["corr_id"].is_null() => {
                // the owner already said yes; the proposal waits for the next approve instead of being lost
                let result = json!({ "status": "unavailable", "summary": "The model daemon is down; approve again when it is back." });
                update(id, "pending", None, Some(&result))?;
                host().db_execute("UPDATE ai_chat_agent_confirmations SET decided_at = NULL WHERE id = ?", &[id])?;
            }
            Ok(reply) => update(id, "sent", reply["corr_id"].as_str(), Some(&outcome(&reply)))?,
            Err(e) => {
                host().log_warning(&format!("ai-chat: confirmed action not started: {e}"));
                update(id, "failed", None, Some(&json!({ "status": "failed", "summary": "The action could not be started." })))?;
            }
        }
        Ok(find_row(id)?.map(|r| present(&r)))
    }

    /// Sends exactly what the owner saw: stored capability, arguments, and question.
    fn run(row: &Value, project: Option<&Value>) -> Result<Value, String> {
        let args: Value = row["args"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| json!({}));
        let peer = row["peer"].as_str().unwrap_or_default();
        let capability = row["capability"].as_str().unwrap_or_default();
        let question = row["question"].as_str().unwrap_or_default();
        let kind = row["kind"].as_str().unwrap_or_default();
        if kind == "thread_open" {
            let project = project.ok_or("thread_open needs a project")?;
            let creator = project["creator"].as_str().unwrap_or_default();
            let shown: Vec<Value> = args["participants"].as_array().cloned().unwrap_or_default();
            // the roster may have changed since the proposal; only current members are invited
            let (current, dropped): (Vec<Value>, Vec<Value>) = shown.into_iter().partition(|p| {
                let endpoint = p.as_str().and_then(|s| s.rsplit('@').next()).unwrap_or_default();
                endpoint == creator || is_member(endpoint, project)
            });
            if current.is_empty() {
                let summary = "No participant is still a member of the project.";
                return Ok(json!({ "status": "rejected", "corr_id": row["id"], "reason": "not_member", "result": { "summary": summary } }));
            }
            let opened = call("POST", "threads", Some(&json!({ "project_ref": project, "participants": current, "topic": question, "caps": args["caps"] })))?;
            let data = json!({ "id": opened["id"], "thread_id": opened["thread_id"], "dropped": dropped });
            return Ok(json!({ "status": "done", "corr_id": opened["thread_id"], "result": { "summary": "Thread opened.", "data": data } }));
        }
        let thread_id = row["thread_id"].as_str().unwrap_or_default();
        match (kind, row["target"].as_str()) {
            ("thread_ask", _) => {
                call("POST", &format!("threads/{thread_id}/ask"), Some(&json!({ "peer": peer, "capability": capability, "question": question, "args": args })))
            }
            (_, Some("local")) => call("POST", "invoke", Some(&json!({ "capability": capability, "args": args, "question": row["question"] }))),
            ("read_question", _) => call(
                "POST",
                "ask",
                Some(&json!({ "peer": peer, "capability": capability, "project_ref": project, "question": question, "args": args })),
            ),
            _ => call("POST", "action", Some(&json!({ "peer": peer, "capability": capability, "project_ref": project, "args": args }))),
        }
    }

    pub fn reject(id: &str) -> Result<Option<Value>, String> {
        Ok(Self::claim(id, "rejected")?.map(|r| present(&r)))
    }

    fn claim(id: &str, status: &str) -> Result<Option<Value>, String> {
        let now = now();
        let claimed = host().db_execute(
            "UPDATE ai_chat_agent_confirmations SET status = ?, decided_at = ?, updated_at = ? WHERE id = ? AND status = 'pending'",
            &[status, &now, &now, id],
        )?;
        if claimed != 1 {
            return Ok(None);
        }
        find_row(id)
    }

    fn expire() -> Result<(), String> {
        let at = host().now();
        let ttl = stamp(at - chrono::Duration::hours(TTL_HOURS));
        let stale = stamp(at - chrono::Duration::seconds(RUNNING_STALE_SECS));
        let now = stamp(at);
        host().db_execute("UPDATE ai_chat_agent_confirmations SET status = 'expired', updated_at = ? WHERE status = 'pending' AND created_at < ?", &[&now, &ttl])?;
        host().db_execute("UPDATE ai_chat_agent_confirmations SET status = 'failed', updated_at = ? WHERE status = 'running' AND updated_at < ?", &[&now, &stale])?;
        Ok(())
    }
}
