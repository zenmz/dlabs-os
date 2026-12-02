//! DCode task worker: claims a queued task, runs one provider turn through the agent runtime, and reports.
//!
//! Plugin-owned composition: it talks HTTP to both the DCode plugin API and the agent runtime,
//! so the core crates stay free of any package dependency.

use std::time::Duration;

use async_trait::async_trait;
use dlabs_agent::tasks::{
    ClaimError, ClaimedTask, RunnableTask, TaskSource, TurnFailure, TurnReply, TurnRunner, WorkerReport,
    heartbeat_state, provider_availability, run_once,
};
use serde_json::{Value, json};

struct DcodeApi {
    base: String,
    http: reqwest::Client,
}

impl DcodeApi {
    fn url(&self, path: &str) -> String {
        format!("{}/api/plugins/dcode{path}", self.base)
    }

    async fn post(&self, path: &str, body: Value) -> Result<(u16, Value), String> {
        let response = self
            .http
            .post(self.url(path))
            .json(&body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let value: Value = response.json().await.unwrap_or(Value::Null);
        Ok((status, value))
    }
}

#[async_trait]
impl TaskSource for DcodeApi {
    async fn runnable(&self) -> Result<Vec<RunnableTask>, String> {
        let response = self
            .http
            .get(self.url("/agent/runnable-tasks"))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !response.status().is_success() {
            return Err("runnable-tasks failed".into());
        }
        let body: Value = response.json().await.map_err(|e| e.to_string())?;
        let tasks = body
            .get("tasks")
            .and_then(Value::as_array)
            .or_else(|| body.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(tasks
            .into_iter()
            .filter_map(|task| {
                Some(RunnableTask {
                    id: task.get("id")?.as_i64()?,
                    provider: task.get("provider").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
                    provider_session_id: task
                        .get("provider_session_id")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    title: task.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
                    description: task.get("description").and_then(Value::as_str).map(str::to_string),
                    cwd: task
                        .get("cwd")
                        .or_else(|| task.get("worktree_path"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                })
            })
            .collect())
    }

    async fn claim(&self, id: i64) -> Result<ClaimedTask, ClaimError> {
        let (status, body) = self
            .post(&format!("/agent/tasks/{id}/claim"), json!({}))
            .await
            .map_err(ClaimError::Other)?;
        if !(200..300).contains(&status) {
            let msg = body
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("claim failed")
                .to_string();
            return match status {
                422 => Err(ClaimError::EngineUnavailable(msg)),
                409 => Err(ClaimError::Conflict),
                _ => Err(ClaimError::Other(msg)),
            };
        }
        let task = body.get("task").unwrap_or(&body);
        let agent_session_id = task
            .get("agent_session_id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| ClaimError::Other("claim returned no agent_session_id".to_string()))?;
        let engine = task
            .pointer("/run/engine")
            .or_else(|| task.get("provider"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let model = task
            .pointer("/run/model")
            .or_else(|| task.get("model"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Ok(ClaimedTask {
            agent_session_id,
            engine,
            model,
            prompt: task.get("prompt").and_then(Value::as_str).map(str::to_string),
            session: task.get("session").and_then(Value::as_str).map(str::to_string),
            cwd: task
                .get("cwd")
                .or_else(|| task.get("worktree_path"))
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    async fn report_provider_session(
        &self,
        id: i64,
        agent_session: &str,
        provider: &str,
        handle: &str,
    ) -> Result<(), String> {
        let (status, body) = self
            .post(
                &format!("/agent/tasks/{id}/provider-session"),
                json!({ "agent_session_id": agent_session, "provider": provider, "provider_session_id": handle }),
            )
            .await?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(body.get("message").and_then(Value::as_str).unwrap_or("request failed").to_string())
        }
    }

    async fn complete(&self, id: i64, status: &str, message: &str) -> Result<(), String> {
        let (code, body) = self
            .post(
                &format!("/agent/tasks/{id}/complete"),
                json!({ "status": status, "message": message }),
            )
            .await?;
        if (200..300).contains(&code) {
            Ok(())
        } else {
            Err(body.get("message").and_then(Value::as_str).unwrap_or("complete failed").to_string())
        }
    }

    async fn request_feedback(&self, id: i64, question: &str) -> Result<(), String> {
        let (code, body) = self
            .post(
                &format!("/agent/tasks/{id}/request-feedback"),
                json!({ "question": question }),
            )
            .await?;
        if (200..300).contains(&code) {
            Ok(())
        } else {
            Err(body.get("message").and_then(Value::as_str).unwrap_or("request-feedback failed").to_string())
        }
    }
}

struct AgentRuntime {
    base: String,
    http: reqwest::Client,
}

#[async_trait]
impl TurnRunner for AgentRuntime {
    async fn run(&self, task: &RunnableTask, prompt: &str, resume: Option<&str>) -> Result<TurnReply, TurnFailure> {
        let session = format!("dcode-{}", task.id);
        let provider = task.provider.as_deref().unwrap_or("claude");
        let response = self
            .http
            .post(format!("{}/v1/sessions/{session}/messages", self.base))
            .json(&json!({
                "text": prompt,
                "started": resume.is_some(),
                "provider": provider,
                "resume_handle": resume,
                "cwd": task.cwd,
            }))
            .send()
            .await
            .map_err(|e| TurnFailure::Failed(e.to_string()))?;
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(TurnReply {
                text: body.get("reply").and_then(Value::as_str).unwrap_or_default().to_string(),
                resume_handle: body.get("resume_handle").and_then(Value::as_str).map(str::to_string),
            });
        }
        let message = body.get("error").and_then(Value::as_str).unwrap_or("turn failed").to_string();
        let code = body.get("code").and_then(Value::as_str).unwrap_or_default();
        if code == "cancelled" {
            Err(TurnFailure::Cancelled)
        } else if code == "provider_unavailable" {
            Err(TurnFailure::EngineUnavailable(message))
        } else if code == "resume_lost"
            || message.contains("No conversation found")
            || message.contains("session not found")
        {
            Err(TurnFailure::ResumeUnavailable)
        } else {
            Err(TurnFailure::Failed(message))
        }
    }
}

fn base(env_key: &str, fallback_port: u16) -> String {
    std::env::var(env_key).unwrap_or_else(|_| format!("http://127.0.0.1:{fallback_port}"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let core = base("DLABS_CORE_API", 5758);
    let agent = base("DLABS_AGENT_API", 13037);
    let poll: u64 = std::env::var("DLABS_DCODE_POLL_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);

    let http = reqwest::Client::new();
    let source = DcodeApi {
        base: core,
        http: http.clone(),
    };
    let runner = AgentRuntime { base: agent, http };
    let mut tick = tokio::time::interval(Duration::from_secs(poll.max(1)));
    let mut last: WorkerReport = WorkerReport::default();

    loop {
        tick.tick().await;
        let available = provider_availability();
        let state = heartbeat_state(&available);
        let providers: Value = serde_json::to_value(&available)?;
        let _ = source.post("/agent/heartbeat", json!({ "providers": providers })).await;
        if state == "no_cli" {
            continue;
        }
        let _ = source.post("/agent/release-orphans", json!({})).await;
        let report = run_once(&source, &runner, &available).await;
        if report != last {
            eprintln!(
                "dcode-worker: claimed={} completed={} failed={} skipped={}",
                report.claimed, report.completed, report.failed, report.skipped
            );
            last = report;
        }
    }
}
