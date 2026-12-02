//! Task worker: claims a queued task, drives one provider turn, and reports what happened.
//!
//! The worker is protocol-agnostic: a task source (any HTTP API shaped by the caller) and a turn
//! runner (the agent server) are injected, so core never depends on a package.

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::provider::{binaries, codex};

/// Canonical DCode AI engines plus the legacy `agy` provider name used before DC4.
pub const ENGINES: [&str; 6] = ["claude", "codex", "antigravity", "opencode", "openai", "orchestrator"];
pub const PROVIDERS: [&str; 3] = ["claude", "agy", "codex"];

/// A failure summary longer than this is cut; the task row must stay a small log line.
pub const MAX_ERROR_CHARS: usize = 500;

/// Prefix used when a stored provider handle can no longer be resumed.
pub const RESUME_LOST_NOTE: &str =
    "(The previous conversation of this task could not be restored. Read the task history before acting.)";

pub fn is_known_engine(engine: &str) -> bool {
    let head = engine.split(':').next().unwrap_or(engine);
    ENGINES.contains(&head) || head == "agy"
}

/// Maps a DCode engine identifier (`antigravity` or legacy `agy`) to the agent runtime's driver key (`agy`).
pub fn runtime_provider(engine: &str) -> &str {
    match engine.split(':').next().unwrap_or(engine) {
        "antigravity" | "agy" => "agy",
        other => other,
    }
}

/// Normalizes an engine string into the provider key `provider-session` validates against `run_engine`.
pub fn session_provider(engine: &str) -> &str {
    engine.split(':').next().unwrap_or(engine)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnableTask {
    pub id: i64,
    /// Configured engine override, or `None` to follow DCode AI settings resolved during claim.
    pub provider: Option<String>,
    pub provider_session_id: Option<String>,
    pub title: String,
    pub description: Option<String>,
    /// The project folder this task's turn runs in; absent means the provider's default workspace.
    pub cwd: Option<String>,
}

/// Claim response returned by the DCode agent API, carrying the resolved run config and built prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClaimedTask {
    pub agent_session_id: String,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub prompt: Option<String>,
    pub session: Option<String>,
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    Conflict,
    /// Claim already placed the task into `feedback` with the unavailable engine message.
    EngineUnavailable(String),
    Other(String),
}

/// One turn's answer: text plus the provider's handle for the next turn, when the provider reports one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnReply {
    pub text: String,
    pub resume_handle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnFailure {
    /// The stored handle is gone; retry once without it.
    ResumeUnavailable,
    EngineUnavailable(String),
    Cancelled,
    Failed(String),
}

/// What the worker needs from the task API. `claim` must be a compare-and-swap.
#[async_trait]
pub trait TaskSource: Send + Sync {
    async fn runnable(&self) -> Result<Vec<RunnableTask>, String>;
    async fn claim(&self, id: i64) -> Result<ClaimedTask, ClaimError>;
    async fn report_provider_session(&self, id: i64, agent_session: &str, provider: &str, handle: &str) -> Result<(), String>;
    async fn complete(&self, id: i64, status: &str, message: &str) -> Result<(), String>;
    async fn request_feedback(&self, id: i64, question: &str) -> Result<(), String> {
        self.complete(id, "failed", question).await
    }
}

#[async_trait]
pub trait TurnRunner: Send + Sync {
    async fn run(&self, task: &RunnableTask, prompt: &str, resume: Option<&str>) -> Result<TurnReply, TurnFailure>;
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WorkerReport {
    pub claimed: usize,
    pub completed: usize,
    pub failed: usize,
    pub skipped: usize,
}

fn prompt_for(task: &RunnableTask, resume_lost: bool) -> String {
    let body = match task.description.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        Some(description) => format!("{}\n\n{}", task.title.trim(), description),
        None => task.title.trim().to_string(),
    };
    if resume_lost {
        format!("{RESUME_LOST_NOTE}\n\n{body}")
    } else {
        body
    }
}

/// Cut to the row's budget on a char boundary.
pub fn truncate(message: &str, max: usize) -> String {
    if message.chars().count() <= max {
        return message.to_string();
    }
    let mut out: String = message.chars().take(max).collect();
    out.push('…');
    out
}

pub fn auto_failure(error: &str) -> String {
    truncate(&format!("(auto: turn berakhir dengan error tanpa laporan status: {error})"), MAX_ERROR_CHARS)
}

/// Extracts the last ```dcode-task-result JSON block (`("done", summary)` or `("feedback", question)`).
pub fn parse_task_result(reply: &str) -> Option<(String, String)> {
    let mut result = None;
    let mut rest = reply;
    while let Some(start) = rest.find("```dcode-task-result") {
        let after = &rest[start + "```dcode-task-result".len()..];
        let Some(nl) = after.find('\n') else { break };
        let body = &after[nl + 1..];
        let Some(end) = body.find("```") else { break };
        let json_str = body[..end].trim();
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
            let status = val.get("status").and_then(serde_json::Value::as_str).unwrap_or("");
            match status {
                "done" => {
                    let msg = val.get("summary").and_then(serde_json::Value::as_str).unwrap_or("Task selesai.");
                    result = Some(("done".to_string(), msg.to_string()));
                }
                "feedback" => {
                    let q = val.get("question").and_then(serde_json::Value::as_str).unwrap_or("Butuh konfirmasi user.");
                    result = Some(("feedback".to_string(), q.to_string()));
                }
                _ => {}
            }
        }
        rest = &body[end + 3..];
    }
    result
}

/// One poll: every runnable task whose engine can actually run gets one turn.
pub async fn run_once<S: TaskSource, R: TurnRunner>(
    source: &S,
    runner: &R,
    available: &BTreeMap<String, bool>,
) -> WorkerReport {
    let mut report = WorkerReport::default();
    let tasks = match source.runnable().await {
        Ok(tasks) => tasks,
        Err(_) => return report,
    };
    for task in tasks {
        if let Some(ref provider) = task.provider {
            if !is_known_engine(provider) {
                let _ = source
                    .complete(
                        task.id,
                        "failed",
                        &truncate(&format!("Provider {provider} is not known to this daemon."), MAX_ERROR_CHARS),
                    )
                    .await;
                report.failed += 1;
                continue;
            }
            let rt = runtime_provider(provider);
            if matches!(rt, "claude" | "agy" | "codex") && !available.get(rt).copied().unwrap_or(false) {
                report.skipped += 1;
                continue;
            }
        }
        let claimed = match source.claim(task.id).await {
            Ok(claimed) => claimed,
            Err(ClaimError::EngineUnavailable(_)) => {
                // `claim` already moved the task into `feedback` with the engine error message.
                report.failed += 1;
                continue;
            }
            Err(_) => {
                // Another worker won the claim or the task is no longer claimable.
                report.skipped += 1;
                continue;
            }
        };
        report.claimed += 1;

        let effective_engine = claimed
            .engine
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(task.provider.as_deref())
            .unwrap_or("claude")
            .to_string();
        let rt_provider = runtime_provider(&effective_engine);
        if matches!(rt_provider, "claude" | "agy" | "codex") && !available.get(rt_provider).copied().unwrap_or(false) {
            let _ = source
                .complete(
                    task.id,
                    "failed",
                    &truncate(&format!("{effective_engine} CLI is not available on this worker."), MAX_ERROR_CHARS),
                )
                .await;
            report.failed += 1;
            continue;
        }

        let mut run_task = task.clone();
        run_task.provider = Some(rt_provider.to_string());
        if let Some(ref cwd) = claimed.cwd {
            run_task.cwd = Some(cwd.clone());
        }

        let prompt = claimed
            .prompt
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| prompt_for(&task, false));
        let resume = match claimed.session.as_deref() {
            Some("") => None,
            Some(s) => Some(s.to_string()),
            None => task.provider_session_id.clone(),
        };

        let mut attempt = runner.run(&run_task, &prompt, resume.as_deref()).await;
        if matches!(attempt, Err(TurnFailure::ResumeUnavailable)) && resume.is_some() {
            attempt = runner.run(&run_task, &prompt_for(&task, true), None).await;
        }
        match attempt {
            Ok(reply) => {
                if let Some(handle) = reply.resume_handle.as_deref().filter(|handle| !handle.is_empty()) {
                    let report_provider = session_provider(&effective_engine);
                    let _ = source
                        .report_provider_session(task.id, &claimed.agent_session_id, report_provider, handle)
                        .await;
                }
                match parse_task_result(&reply.text) {
                    Some((status, msg)) if status == "feedback" => {
                        let _ = source.request_feedback(task.id, &msg).await;
                    }
                    Some((_, msg)) => {
                        let _ = source.complete(task.id, "done", &truncate(msg.trim(), MAX_ERROR_CHARS)).await;
                    }
                    None => {
                        let _ = source.complete(task.id, "done", &truncate(reply.text.trim(), MAX_ERROR_CHARS)).await;
                    }
                }
                report.completed += 1;
            }
            Err(TurnFailure::ResumeUnavailable) => {
                let _ = source.complete(task.id, "failed", &auto_failure("provider tidak bisa melanjutkan sesi")).await;
                report.failed += 1;
            }
            Err(TurnFailure::EngineUnavailable(reason)) => {
                let _ = source.complete(task.id, "failed", &truncate(&reason, MAX_ERROR_CHARS)).await;
                report.failed += 1;
            }
            Err(TurnFailure::Cancelled) => {
                let _ = source.complete(task.id, "cancelled", "Dibatalkan lewat permintaan state.").await;
                report.failed += 1;
            }
            Err(TurnFailure::Failed(message)) => {
                let _ = source.complete(task.id, "failed", &auto_failure(&message)).await;
                report.failed += 1;
            }
        }
    }
    report
}

/// Which providers can run on this machine right now. Codex also needs its own login.
pub fn provider_availability() -> BTreeMap<String, bool> {
    let claude = binaries::resolve("claude", Some("CLAUDE_CLI_PATH")).is_some();
    let agy = binaries::resolve("agy", Some("AGY_CLI_PATH")).is_some();
    let codex_cli = binaries::resolve("codex", Some("CODEX_CLI_PATH")).is_some();
    let codex_logged_in = codex::default_home().join("auth.json").is_file();
    let opencode = binaries::resolve("opencode", None).is_some();
    BTreeMap::from([
        ("claude".to_string(), claude),
        ("antigravity".to_string(), agy),
        ("agy".to_string(), agy),
        ("codex".to_string(), codex_cli && codex_logged_in),
        ("opencode".to_string(), opencode),
    ])
}

/// `no_cli` only when not one provider can run; otherwise the daemon is ready.
pub fn heartbeat_state(providers: &BTreeMap<String, bool>) -> &'static str {
    if providers.values().any(|can_run| *can_run) {
        "ready"
    } else {
        "no_cli"
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct FakeSource {
        tasks: Vec<RunnableTask>,
        claims: Mutex<Vec<i64>>,
        claim_override: Mutex<Option<Result<ClaimedTask, ClaimError>>>,
        sessions: Mutex<Vec<(i64, String, String, String)>>,
        completions: Mutex<Vec<(i64, String, String)>>,
        feedbacks: Mutex<Vec<(i64, String)>>,
    }

    #[async_trait]
    impl TaskSource for FakeSource {
        async fn runnable(&self) -> Result<Vec<RunnableTask>, String> {
            Ok(self.tasks.clone())
        }
        async fn claim(&self, id: i64) -> Result<ClaimedTask, ClaimError> {
            self.claims.lock().unwrap().push(id);
            if let Some(res) = self.claim_override.lock().unwrap().take() {
                return res;
            }
            Ok(ClaimedTask {
                agent_session_id: format!("sess-{id}"),
                ..Default::default()
            })
        }
        async fn report_provider_session(&self, id: i64, agent_session: &str, provider: &str, handle: &str) -> Result<(), String> {
            self.sessions
                .lock()
                .unwrap()
                .push((id, agent_session.to_string(), provider.to_string(), handle.to_string()));
            Ok(())
        }
        async fn complete(&self, id: i64, status: &str, message: &str) -> Result<(), String> {
            self.completions.lock().unwrap().push((id, status.to_string(), message.to_string()));
            Ok(())
        }
        async fn request_feedback(&self, id: i64, question: &str) -> Result<(), String> {
            self.feedbacks.lock().unwrap().push((id, question.to_string()));
            Ok(())
        }
    }

    struct FakeRunner {
        calls: Mutex<Vec<(Option<String>, Option<String>, String)>>,
        replies: Mutex<Vec<Result<TurnReply, TurnFailure>>>,
    }

    impl FakeRunner {
        fn new(replies: Vec<Result<TurnReply, TurnFailure>>) -> Self {
            Self { calls: Mutex::new(Vec::new()), replies: Mutex::new(replies) }
        }
    }

    #[async_trait]
    impl TurnRunner for FakeRunner {
        async fn run(&self, task: &RunnableTask, prompt: &str, resume: Option<&str>) -> Result<TurnReply, TurnFailure> {
            self.calls
                .lock()
                .unwrap()
                .push((task.provider.clone(), resume.map(str::to_string), prompt.to_string()));
            self.replies.lock().unwrap().remove(0)
        }
    }

    fn task(id: i64, provider: Option<&str>) -> RunnableTask {
        RunnableTask {
            id,
            provider: provider.map(str::to_string),
            provider_session_id: None,
            title: format!("Task {id}"),
            description: None,
            cwd: None,
        }
    }

    fn all_available() -> BTreeMap<String, bool> {
        BTreeMap::from([("claude".into(), true), ("agy".into(), true), ("codex".into(), true)])
    }

    #[tokio::test]
    async fn an_unknown_provider_fails_without_claiming() {
        let source = FakeSource { tasks: vec![task(1, Some("gpt"))], ..Default::default() };
        let runner = FakeRunner::new(vec![]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.failed, 1);
        assert!(source.claims.lock().unwrap().is_empty());
        assert!(source.completions.lock().unwrap()[0].2.contains("Provider gpt is not known"));
    }

    #[tokio::test]
    async fn a_provider_that_cannot_run_is_skipped() {
        let source = FakeSource { tasks: vec![task(2, Some("codex"))], ..Default::default() };
        let runner = FakeRunner::new(vec![]);
        let mut available = all_available();
        available.insert("codex".into(), false);
        let report = run_once(&source, &runner, &available).await;
        assert_eq!(report.skipped, 1);
        assert!(source.claims.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_turn_reports_its_handle_and_completes() {
        let source = FakeSource { tasks: vec![task(3, Some("antigravity"))], ..Default::default() };
        let runner = FakeRunner::new(vec![Ok(TurnReply { text: "Selesai".into(), resume_handle: Some("h-9".into()) })]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.completed, 1);
        assert_eq!(
            source.sessions.lock().unwrap()[0],
            (3, "sess-3".into(), "antigravity".into(), "h-9".into())
        );
        assert_eq!(runner.calls.lock().unwrap()[0].0.as_deref(), Some("agy"));
        assert_eq!(source.completions.lock().unwrap()[0], (3, "done".into(), "Selesai".into()));
    }

    #[tokio::test]
    async fn a_task_without_provider_follows_the_claimed_dcode_ai_engine() {
        let source = FakeSource {
            tasks: vec![task(6, None)],
            claim_override: Mutex::new(Some(Ok(ClaimedTask {
                agent_session_id: "sess-6".into(),
                engine: Some("antigravity".into()),
                model: Some("gemini-pro".into()),
                prompt: Some("Built prompt".into()),
                session: Some(String::new()),
                cwd: Some("/srv/app".into()),
            }))),
            ..Default::default()
        };
        let runner = FakeRunner::new(vec![Ok(TurnReply {
            text: "```dcode-task-result\n{\"status\":\"done\",\"summary\":\"Shipped\"}\n```".into(),
            resume_handle: Some("agy-7".into()),
        })]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.completed, 1);
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls[0].0.as_deref(), Some("agy"));
        assert_eq!(calls[0].1, None);
        assert_eq!(calls[0].2, "Built prompt");
        assert_eq!(source.sessions.lock().unwrap()[0].2, "antigravity");
        assert_eq!(source.completions.lock().unwrap()[0], (6, "done".into(), "Shipped".into()));
    }

    #[tokio::test]
    async fn an_unavailable_claimed_engine_leaves_feedback_intact() {
        let source = FakeSource {
            tasks: vec![task(7, None)],
            claim_override: Mutex::new(Some(Err(ClaimError::EngineUnavailable("OpenCode missing".into())))),
            ..Default::default()
        };
        let runner = FakeRunner::new(vec![]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.failed, 1);
        assert!(source.completions.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_lost_resume_retries_once_without_the_handle() {
        let mut resumed = task(4, Some("agy"));
        resumed.provider_session_id = Some("h-old".into());
        let source = FakeSource { tasks: vec![resumed], ..Default::default() };
        let runner = FakeRunner::new(vec![
            Err(TurnFailure::ResumeUnavailable),
            Ok(TurnReply { text: "Lanjut".into(), resume_handle: None }),
        ]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.completed, 1);
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1.as_deref(), Some("h-old"));
        assert!(calls[0].2 == "Task 4");
        assert_eq!(calls[1].1, None);
        assert!(calls[1].2.starts_with(RESUME_LOST_NOTE));
    }

    #[tokio::test]
    async fn an_error_turn_is_summarized_and_cut() {
        let source = FakeSource { tasks: vec![task(5, Some("claude"))], ..Default::default() };
        let runner = FakeRunner::new(vec![Err(TurnFailure::Failed("x".repeat(900)))]);
        let report = run_once(&source, &runner, &all_available()).await;
        assert_eq!(report.failed, 1);
        let completion = &source.completions.lock().unwrap()[0];
        assert_eq!(completion.1, "failed");
        assert!(completion.2.starts_with("(auto: turn berakhir dengan error"));
        assert!(completion.2.chars().count() <= MAX_ERROR_CHARS + 1);
    }

    #[test]
    fn no_cli_only_when_not_one_provider_can_run() {
        let none = BTreeMap::from([("claude".into(), false), ("agy".into(), false), ("codex".into(), false)]);
        assert_eq!(heartbeat_state(&none), "no_cli");
        let one = BTreeMap::from([("claude".into(), false), ("agy".into(), true), ("codex".into(), false)]);
        assert_eq!(heartbeat_state(&one), "ready");
    }
}
