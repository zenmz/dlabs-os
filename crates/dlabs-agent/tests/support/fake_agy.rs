//! Test double for `agy acp` and `agy models`, shaped after the recorded agy transcripts. Scenario via FAKE_AGY_SCENARIO, record log via FAKE_AGY_LOG.
#![allow(clippy::print_stdout, clippy::expect_used, clippy::unwrap_used)]

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
struct Fake {
    scenario: String,
    log: Option<String>,
    out: Arc<Mutex<std::io::Stdout>>,
    pending: Arc<Mutex<HashMap<i64, Sender<Value>>>>,
    sessions: Arc<Mutex<HashMap<String, HashMap<String, Value>>>>,
    cancelled: Arc<AtomicBool>,
}

impl Fake {
    fn send(&self, msg: Value) {
        if let Ok(mut out) = self.out.lock() {
            let _ = writeln!(out, "{msg}");
            let _ = out.flush();
        }
    }

    fn record(&self, entry: Value) {
        if let Some(path) = &self.log
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = writeln!(f, "{entry}");
        }
    }

    fn update(&self, sid: &str, upd: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": sid, "update": upd}}));
    }

    fn ask(&self, rid: i64, sid: &str, name: &str, kind: &str) -> bool {
        let (tx, rx) = channel();
        if let Ok(mut p) = self.pending.lock() {
            p.insert(rid, tx);
        }
        self.send(json!({"jsonrpc": "2.0", "id": rid, "method": "session/request_permission", "params": {
            "sessionId": sid,
            "toolCall": {"name": name, "kind": kind, "title": name},
            "options": [{"optionId": "allow", "name": "Allow", "kind": "allow_once"}, {"optionId": "deny", "name": "Deny", "kind": "reject_once"}]
        }}));
        let result = rx.recv_timeout(Duration::from_secs(10)).unwrap_or(Value::Null);
        let outcome = result.get("outcome").cloned().unwrap_or(Value::Null);
        let choice = outcome.get("optionId").or_else(|| outcome.get("outcome")).and_then(Value::as_str).unwrap_or("").to_string();
        self.record(json!({"permission": name, "kind": kind, "choice": choice}));
        choice == "allow"
    }

    fn session_field(&self, sid: &str, key: &str) -> Value {
        self.sessions.lock().ok().and_then(|s| s.get(sid).and_then(|m| m.get(key).cloned())).unwrap_or(Value::Null)
    }

    fn prompt(&self, rid: Value, params: Value) {
        let sid = params["sessionId"].as_str().unwrap_or("").to_string();
        let text = params["prompt"][0]["text"].as_str().unwrap_or("").to_string();
        self.record(json!({"prompt": text, "session": sid, "persona": self.session_field(&sid, "persona"), "model": self.session_field(&sid, "model"), "level": self.session_field(&sid, "level")}));
        let done = |usage: Value| json!({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": "end_turn", "usage": usage}});
        match self.scenario.as_str() {
            "slow" => {
                for _ in 0..100 {
                    if self.cancelled.load(Ordering::SeqCst) {
                        self.send(json!({"jsonrpc": "2.0", "id": rid, "result": {"stopReason": "cancelled", "usage": {}}}));
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            "bypass" => {
                self.update(&sid, json!({"sessionUpdate": "tool_call", "toolCallId": "c-x", "name": "update_steps", "kind": "other", "status": "completed"}));
                self.update(&sid, json!({"sessionUpdate": "tool_call_update", "toolCallId": "c-y", "name": "search_web", "kind": "search", "status": "completed"}));
                self.update(&sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "found it"}}));
                self.send(done(json!({})));
                return;
            }
            "silent" => {
                self.ask(9004, &sid, "write_file", "edit");
                self.send(done(json!({})));
                return;
            }
            "write" => {
                let wrote = self.ask(9001, &sid, "write_file", "edit");
                let ran = self.ask(9002, &sid, "run_command", "execute");
                let mcp = self.ask(9003, &sid, "mcp_dlabs_get_desktop_context", "other");
                let py = |b: bool| if b { "True" } else { "False" };
                self.update(&sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": format!("wrote={} ", py(wrote))}}));
                self.update(&sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": format!("ran={} mcp={}", py(ran), py(mcp))}}));
                self.send(done(json!({"inputTokens": 12, "outputTokens": 3})));
                return;
            }
            _ => {}
        }
        self.update(&sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "OK"}}));
        self.send(done(json!({"inputTokens": 12, "outputTokens": 3})));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|a| a == "acp") {
        println!("gemini-3.8-flash-medium\tGemini 3.8 Flash (Medium)");
        return;
    }
    let fake = Fake {
        scenario: std::env::var("FAKE_AGY_SCENARIO").unwrap_or_else(|_| "write".into()),
        log: std::env::var("FAKE_AGY_LOG").ok(),
        out: Arc::new(Mutex::new(std::io::stdout())),
        pending: Arc::default(),
        sessions: Arc::default(),
        cancelled: Arc::default(),
    };
    fake.record(json!({"argv": args}));
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            if let Some(id) = msg.get("id").and_then(Value::as_i64)
                && let Some(tx) = fake.pending.lock().ok().and_then(|mut p| p.remove(&id))
            {
                let _ = tx.send(msg.get("result").cloned().unwrap_or(json!({})));
            }
            continue;
        };
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let rid = msg.get("id").cloned().unwrap_or(Value::Null);
        match method {
            "initialize" => {
                if fake.scenario == "noauth" {
                    eprintln!("Authentication required. Please visit the URL to log in");
                    return;
                }
                fake.send(json!({"jsonrpc": "2.0", "id": rid, "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": true}}}));
            }
            "session/new" => {
                let sid = {
                    let mut sessions = fake.sessions.lock().expect("sessions");
                    let sid = format!("sess-{}", sessions.len() + 1);
                    let persona = params.pointer("/_meta/antigravity/systemPrompt/append").cloned().unwrap_or(Value::Null);
                    sessions.insert(sid.clone(), HashMap::from([("persona".to_string(), persona)]));
                    sid
                };
                fake.record(json!({"new": sid, "mcp": params.get("mcpServers")}));
                fake.send(json!({"jsonrpc": "2.0", "id": rid, "result": {"sessionId": sid}}));
            }
            "session/load" => {
                let sid = params["sessionId"].as_str().unwrap_or("").to_string();
                if sid == "gone" {
                    fake.send(json!({"jsonrpc": "2.0", "id": rid, "error": {"code": -32000, "message": "not found"}}));
                    continue;
                }
                if let Ok(mut s) = fake.sessions.lock() {
                    s.insert(sid.clone(), HashMap::from([("persona".to_string(), json!("restored"))]));
                }
                fake.update(&sid, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "REPLAYED HISTORY"}}));
                fake.record(json!({"load": sid}));
                fake.send(json!({"jsonrpc": "2.0", "id": rid, "result": {}}));
            }
            "session/set_config_option" => {
                let key = if params["configId"] == "model" { "model" } else { "level" };
                let sid = params["sessionId"].as_str().unwrap_or("").to_string();
                if let Ok(mut s) = fake.sessions.lock() {
                    s.entry(sid).or_default().insert(key.to_string(), params["value"].clone());
                }
                fake.send(json!({"jsonrpc": "2.0", "id": rid, "result": {}}));
            }
            "session/prompt" => {
                let f = fake.clone();
                std::thread::spawn(move || f.prompt(rid, params));
            }
            "session/cancel" => fake.cancelled.store(true, Ordering::SeqCst),
            _ => {}
        }
    }
}
