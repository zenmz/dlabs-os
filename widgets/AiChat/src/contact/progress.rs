//! Progress of the projects a contact shares with the owner, as data for one DChat reply; the model gets no tool.
//! Every read passes the agent-mesh policy as that contact, so only roster members see a project.

use super::delegate;
use crate::host::host;
use serde_json::{Map, Value, json};

const MAX_PROJECTS: usize = 3;
const MAX_ROWS: usize = 40;
const MAX_CHARS: usize = 16_000;
const PAST_DAYS: i64 = 30;
const FUTURE_DAYS: i64 = 14;

/// One project the contact shares with the owner: its reference (`{provider, uid, owner}`) and title.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedProject {
    pub reference: Value,
    pub title: String,
}

/// The agent-mesh pieces a progress read needs: roster, policy, registry and audit log.
pub trait AgentMesh {
    fn enabled(&self) -> bool;
    fn shared_projects(&self, contact: &str) -> Vec<SharedProject>;
    /// A refusal reason when the contact may not ask anything right now.
    fn preflight(&self, contact: &str) -> Option<String>;
    /// Whether the policy lets `contact` ask `capability` about `project`.
    fn allows(&self, contact: &str, project: &Value, capability: &str, args: &Value) -> bool;
    /// Reads as the owner (as a peer these capabilities would start another model session); the result's `data`.
    fn read_as_owner(&self, capability: &str, args: &Value) -> Result<Option<Value>, String>;
    fn audit(&self, entry: Value);
    /// The gate of a contact's legacy `dagent/query` (core audits a refusal): a refusal reason, `None` to answer.
    fn legacy_gate(&self, sender: &str, message_id: &str) -> Option<String>;
    /// Answers a legacy query with `dagent/reply` to `asker`.
    fn legacy_reply(&self, asker: &str, in_reply_to: &str, answer: &str) -> Result<(), String>;
}

/// A peer-written name or title for one line: no control characters, no marker look-alikes, capped.
pub fn clean_line(text: &str, max: usize) -> String {
    let mut spaced = String::with_capacity(text.len());
    let mut in_gap = false;
    for c in text.chars() {
        let invisible = c.is_control()
            || c.is_whitespace()
            || matches!(c, '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{E000}'..='\u{F8FF}');
        if invisible {
            if !in_gap {
                spaced.push(' ');
            }
            in_gap = true;
        } else {
            spaced.push(c);
            in_gap = false;
        }
    }
    let mut out = String::with_capacity(spaced.len());
    let chars: Vec<char> = spaced.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let run = chars[i..].iter().take_while(|x| **x == c).count();
        if (c == '<' || c == '>') && run >= 3 {
            i += run;
            continue;
        }
        out.extend(std::iter::repeat_n(c, run));
        i += run;
    }
    let clean = out.trim().replace('@', "＠");
    if clean.chars().count() > max {
        let mut cut: String = clean.chars().take(max.saturating_sub(1)).collect();
        cut.push('…');
        cut
    } else {
        clean
    }
}

fn clean_value(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(clean_line(s, 200)),
        other => other.clone(),
    }
}

/// Kept fields of the first rows, plus the real count as `{name}_total`.
fn rows(out: &mut Map<String, Value>, name: &str, rows: Option<&Value>, fields: &[&str]) {
    let rows: Vec<&Map<String, Value>> = rows.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect();
    let kept: Vec<Value> = rows
        .iter()
        .take(MAX_ROWS)
        .map(|row| {
            let mut m = Map::new();
            for (k, v) in row.iter() {
                let scalar = matches!(v, Value::Bool(_) | Value::Number(_)) || v.as_str().is_some_and(|s| !s.is_empty());
                if fields.contains(&k.as_str()) && scalar {
                    m.insert(k.clone(), clean_value(v));
                }
            }
            Value::Object(m)
        })
        .collect();
    out.insert(name.to_string(), Value::Array(kept));
    out.insert(format!("{name}_total"), json!(rows.len()));
}

/// Drops the last half of the longest list, so one busy project cannot push the others out.
fn shrink(mut projects: Vec<Value>) -> Vec<Value> {
    let mut longest: (usize, usize, &str) = (0, 0, "");
    for (i, project) in projects.iter().enumerate() {
        for name in ["tasks", "code_tasks", "commits"] {
            let n = project.get(name).and_then(Value::as_array).map_or(0, Vec::len);
            if n > longest.0 {
                longest = (n, i, name);
            }
        }
    }
    let (count, i, name) = longest;
    if count == 0 {
        projects.pop();
        return projects;
    }
    if let Some(list) = projects[i].get_mut(name).and_then(Value::as_array_mut) {
        list.truncate(count / 2);
    }
    projects
}

fn read(mesh: &dyn AgentMesh, contact: &str, project: &Value, capability: &str, args: Value) -> Result<Option<Value>, String> {
    if !mesh.allows(contact, project, capability, &args) {
        return Ok(None);
    }
    let mut call = json!({"project_ref": project});
    if let (Some(call), Some(extra)) = (call.as_object_mut(), args.as_object()) {
        call.extend(extra.clone());
    }
    Ok(mesh.read_as_owner(capability, &call)?.filter(Value::is_object))
}

fn project(mesh: &dyn AgentMesh, contact: &str, project: &Value) -> Result<Map<String, Value>, String> {
    let now = host().now();
    let since = (now - chrono::Duration::days(PAST_DAYS)).format("%Y-%m-%d").to_string();
    let until = now.format("%Y-%m-%d").to_string();
    let ahead = (now + chrono::Duration::days(FUTURE_DAYS)).format("%Y-%m-%d").to_string();
    let mut out = Map::new();

    if let Some(progress) = read(mesh, contact, project, "dproject.project_progress", json!({}))? {
        let keep = ["status", "start_date", "end_date", "progress", "task_count", "task_by_status", "overdue_count"];
        let fields: Map<String, Value> = progress
            .get("project")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter(|(k, _)| keep.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        out.insert("progress".into(), Value::Object(fields));
    }
    if let Some(schedule) = read(mesh, contact, project, "dproject.schedule", json!({"since": since, "until": ahead}))? {
        rows(&mut out, "tasks", schedule.get("tasks"), &["title", "module", "assignee", "status", "progress", "start_date", "due_date"]);
    }
    if let Some(activity) = read(mesh, contact, project, "dcode.activity", json!({"since": since, "until": until}))? {
        rows(&mut out, "code_tasks", activity.get("tasks"), &["title", "status", "updated_at"]);
        rows(&mut out, "commits", activity.get("commits"), &["subject", "at"]);
    }
    Ok(out)
}

/// One entry per shared project (at most three), empty whenever the mesh, the owner's switch or the policy says no.
pub fn for_contact(contact: &str) -> Vec<Value> {
    let Some(mesh) = host().agent_mesh() else { return Vec::new() };
    if !mesh.enabled() || !delegate::progress() {
        return Vec::new();
    }
    let projects = mesh.shared_projects(contact);
    if projects.is_empty() || mesh.preflight(contact).is_some() {
        return Vec::new();
    }
    let read_at = host().now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let mut out = Vec::new();
    for shared in projects.iter().take(MAX_PROJECTS) {
        let data = match project(mesh.as_ref(), contact, &shared.reference) {
            Ok(data) => data,
            Err(e) => {
                // progress is optional: the reply goes out without it
                host().log_warning(&format!("ai-chat: project progress unreadable: {e}"));
                return Vec::new();
            }
        };
        if data.is_empty() {
            continue;
        }
        let summary: Vec<&str> = data.keys().map(String::as_str).collect();
        mesh.audit(json!({
            "sender": contact, "kind": "dchat_progress", "decision": "answered", "project": shared.reference, "summary": summary.join(", "),
        }));
        let mut entry = Map::new();
        entry.insert("project".into(), json!(clean_line(&shared.title, 200)));
        entry.insert("read_at".into(), json!(read_at));
        entry.extend(data);
        out.push(Value::Object(entry));
    }
    while !out.is_empty() && Value::Array(out.clone()).to_string().len() > MAX_CHARS {
        out = shrink(out);
    }
    out
}
