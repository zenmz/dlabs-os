//! The core agent mesh through the package SDK (`/api/sdk/v1/agent-mesh/*`, capability `agents.mesh`) on loopback.

use super::progress::{AgentMesh, SharedProject};
use crate::host::{HttpReply, host};
use crate::service::kernel_port;
use serde_json::{Value, json};

const PACKAGE: &str = "ai-chat";

/// Roster, policy, registry and audit log of the core mesh.
#[derive(Debug, Default)]
pub struct CoreMesh;

pub(crate) fn call(method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let url = format!("http://127.0.0.1:{}/api/sdk/v1/agent-mesh/{path}", kernel_port("core", 5758));
    let headers = [("accept", "application/json"), ("content-type", "application/json"), ("x-dlabsos-package", PACKAGE)];
    let encoded = body.map(Value::to_string);
    let reply: HttpReply = host().http(method, &url, &headers, encoded.as_deref().map(str::as_bytes))?;
    if !reply.successful() {
        return Err(format!("agent mesh {path}: HTTP {}", reply.status));
    }
    Ok(reply.json())
}

impl AgentMesh for CoreMesh {
    fn enabled(&self) -> bool {
        call("GET", "status", None).is_ok_and(|v| v["enabled"] == true)
    }

    fn shared_projects(&self, contact: &str) -> Vec<SharedProject> {
        let Ok(body) = call("GET", &format!("shared-projects/{contact}"), None) else { return Vec::new() };
        body["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| SharedProject {
                reference: item["project_ref"].clone(),
                title: item["title"].as_str().unwrap_or_default().to_string(),
            })
            .collect()
    }

    fn preflight(&self, contact: &str) -> Option<String> {
        match call("POST", "preflight", Some(&json!({ "sender": contact }))) {
            Ok(body) => body["reason"].as_str().map(str::to_string),
            // an unreachable mesh refuses, so no progress leaves without the policy
            Err(e) => Some(e),
        }
    }

    fn allows(&self, contact: &str, project: &Value, capability: &str, args: &Value) -> bool {
        let request = json!({ "sender": contact, "kind": "ask", "project_ref": project, "capability": capability, "args": args });
        call("POST", "decide", Some(&request)).is_ok_and(|v| v["outcome"] == "allow")
    }

    fn read_as_owner(&self, capability: &str, args: &Value) -> Result<Option<Value>, String> {
        let result = call("POST", "invoke", Some(&json!({ "capability": capability, "args": args })))?;
        if result["status"] != "answered" {
            return Ok(None);
        }
        Ok(result["result"].get("data").filter(|d| d.is_object()).cloned())
    }

    fn audit(&self, entry: Value) {
        if let Err(e) = call("POST", "audit", Some(&entry)) {
            host().log_warning(&format!("ai-chat: progress read not audited: {e}"));
        }
    }

    fn legacy_gate(&self, sender: &str, message_id: &str) -> Option<String> {
        match call("POST", "legacy-gate", Some(&json!({ "sender": sender, "message_id": message_id }))) {
            Ok(body) => body["reason"].as_str().map(str::to_string),
            // an unreachable mesh refuses, so no answer leaves without the policy
            Err(e) => Some(e),
        }
    }

    fn legacy_reply(&self, asker: &str, in_reply_to: &str, answer: &str) -> Result<(), String> {
        let body = call("POST", "legacy-reply", Some(&json!({ "endpoint_id": asker, "in_reply_to": in_reply_to, "answer": answer })))?;
        if body["sent"] == true { Ok(()) } else { Err("the reply could not be queued".into()) }
    }
}
