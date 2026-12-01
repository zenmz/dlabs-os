//! DCode's orchestrator: a lead model plans, workers make every change, results come back to the lead.
//!
//! Upstream ran this inside termd (`daemon/dcode/orchestrator.go`); here it runs on the core's provider runtime. The
//! loop, the delegate-block contract and the round accounting follow upstream so the panel's rendering is unchanged.

use std::collections::BTreeMap;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use crate::provider::service::{Providers, TurnRequest};
use crate::provider::{SessionSpec, TurnError};
use crate::types::{AgentEvent, DelegateTask};

const MAX_ROUNDS: u32 = 5;
const MAX_FIXES: u32 = 2;
const MAX_TASKS: usize = 6;
const PARALLEL: usize = 4;
const RESULT_CHARS: usize = 6000;
const DELEGATE_OPEN: &str = "```dcode-delegate";

/// One engine + model the orchestrator can run as lead or worker.
#[derive(Debug, Clone)]
pub struct Member {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub model: String,
}

impl Member {
    fn display(&self) -> String {
        if !self.label.is_empty() {
            return self.label.clone();
        }
        let model = if self.model.is_empty() { "default" } else { &self.model };
        format!("{} · {model}", self.provider)
    }
}

/// What one member's turn produced, as the round loop needs it.
#[derive(Debug, Clone, Default)]
pub struct MemberOutcome {
    pub text: String,
    pub ok: bool,
    pub error: String,
    pub session: Option<String>,
}

/// Runs one member's turn. Injected so the loop can be tested without a model.
pub trait MemberRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        member: &'a Member,
        prompt: String,
        session: Option<String>,
        cancel: CancellationToken,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<MemberOutcome, TurnError>> + Send + 'a>,
    >;
}

/// The real runner: Claude through the session manager (its only driver), the other engines through the provider pool.
pub struct ProviderRunner {
    pub providers: Arc<Providers>,
    pub manager: Arc<crate::manager::AgentManager>,
    pub cwd: String,
}

impl MemberRunner for ProviderRunner {
    fn run<'a>(
        &'a self,
        member: &'a Member,
        prompt: String,
        session: Option<String>,
        cancel: CancellationToken,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<MemberOutcome, TurnError>> + Send + 'a>,
    > {
        Box::pin(async move {
            if member.provider == "claude" {
                return run_claude(self, member, prompt, session, cancel).await;
            }
            let spec = SessionSpec {
                session_key: session.clone().unwrap_or_default(),
                cwd: self.cwd.clone().into(),
                resume_handle: session.clone(),
                model: Some(member.model.clone()).filter(|m| !m.is_empty()),
                ..Default::default()
            };
            let turn = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    return Err(TurnError::new(crate::provider::TurnCode::Cancelled, "The orchestration was cancelled."));
                }
                turn = self.providers.run(
                    &member.provider,
                    TurnRequest {
                        key: session.unwrap_or_default(),
                        text: prompt,
                        started: true,
                        ephemeral: true,
                        spec,
                    },
                ) => turn?,
            };
            Ok(MemberOutcome {
                text: turn.reply,
                ok: true,
                error: String::new(),
                session: turn.resume_handle,
            })
        })
    }
}

/// The lead's block: `{"tasks":[{"worker":"w1","task":"…"}]}` inside one fence.
#[derive(Debug, PartialEq)]
pub enum Delegate {
    /// The lead answered without delegating.
    None,
    Tasks(Vec<(String, String)>),
    Invalid(String),
}

pub fn parse_delegate(text: &str, workers: &[String]) -> Delegate {
    let Some(start) = text.rfind(DELEGATE_OPEN) else {
        return Delegate::None;
    };
    let body = &text[start + DELEGATE_OPEN.len()..];
    let Some(body) = body.strip_prefix('\n') else {
        return Delegate::Invalid("the dcode-delegate block is not closed".into());
    };
    let Some(end) = body.find("```") else {
        return Delegate::Invalid("the dcode-delegate block is not closed".into());
    };
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(body[..end].trim()) else {
        return Delegate::Invalid("invalid JSON in the dcode-delegate block".into());
    };
    let Some(tasks) = parsed.get("tasks").and_then(serde_json::Value::as_array) else {
        return Delegate::Invalid("the block needs a tasks array".into());
    };
    if tasks.is_empty() || tasks.len() > MAX_TASKS {
        return Delegate::Invalid(format!("a round needs 1-{MAX_TASKS} tasks, got {}", tasks.len()));
    }
    let mut out = Vec::new();
    for (index, task) in tasks.iter().enumerate() {
        let worker = task.get("worker").and_then(|v| v.as_str()).unwrap_or_default();
        let text = task.get("task").and_then(|v| v.as_str()).unwrap_or_default();
        if !workers.iter().any(|w| w == worker) {
            return Delegate::Invalid(format!("task {} uses unknown worker {:?}", index + 1, worker));
        }
        if text.trim().is_empty() {
            return Delegate::Invalid(format!("task {} has an empty task text", index + 1));
        }
        out.push((worker.to_string(), text.to_string()));
    }
    Delegate::Tasks(out)
}

/// The lead's standing instructions, upstream's wording: the lead coordinates, workers change the project.
pub fn instructions(workers: &[Member]) -> String {
    let mut listing = String::new();
    for worker in workers {
        listing.push_str(&format!("- {}: {}\n", worker.id, worker.display()));
    }
    format!(
        "You are the LEAD of a DCode orchestration. You coordinate: you plan the work, split it into self-contained \
sub-tasks, delegate them to worker agents and check their results. The workers make every change to the project.

Available workers:
{listing}
Rules:
- Workers do NOT see this conversation. Every task must be self-contained: state the goal, the relevant files, the \
constraints and the expected output.
- Workers share the same project folder with full access (they can edit files and run commands). Tasks running in the \
same round must not edit the same files.
- To delegate, end your reply with exactly one fenced block:
{DELEGATE_OPEN}
{{\"tasks\":[{{\"worker\":\"w1\",\"task\":\"...\"}}]}}
```
  with 1-{MAX_TASKS} tasks per round. Worker results come back in the next message.
- You may read files to plan and to check results. You must NOT edit, create, move or delete files yourself, and must \
NOT run commands that change anything: delegate all of that.
- A result with ok=\"false\" means that task is NOT done. Hand it again in the next round, preferably to a different \
worker, with the task text adjusted if the error shows why it failed. Never close the job while a needed task is \
still failed.
- Answer without the block only when the request needs no change (a question, an explanation) or when the results \
finish the job; then summarise what was done and by which worker.
- At most {MAX_ROUNDS} delegation rounds."
    )
}

fn worker_prompt(preamble: &str, task: &str) -> String {
    let body = format!(
        "You are a worker in a DCode orchestration. Do this task in the project folder and finish with a short report of \
what you did and found.\n\nTask:\n{task}"
    );
    if preamble.is_empty() { body } else { format!("{preamble}\n\n---\n\n{body}") }
}

fn tail(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        return trimmed.to_string();
    }
    let skip = trimmed.chars().count() - max;
    trimmed.chars().skip(skip).collect::<String>()
}

pub struct Orchestration {
    pub cwd: String,
    pub prompt: String,
    pub preamble: String,
    pub worker_preamble: String,
    pub lead: Member,
    pub workers: Vec<Member>,
    pub session: String,
    /// Dropping the client's stream cancels this; workers and the lead stop.
    pub cancel: CancellationToken,
}

/// Drives lead rounds and parallel workers; `emit` receives the same events a single turn would.
pub async fn run(
    runner: Arc<dyn MemberRunner>,
    req: Orchestration,
    emit: impl Fn(AgentEvent) + Send + Sync,
) -> Result<String, TurnError> {
    let known: Vec<String> = req.workers.iter().map(|w| w.id.clone()).collect();
    let by_id: BTreeMap<String, Member> = req.workers.iter().map(|w| (w.id.clone(), w.clone())).collect();

    let mut lead_session = req.session.clone();
    let mut prompt = format!("{}\n\nUser request:\n{}", instructions(&req.workers), req.prompt);
    let mut tasks_run = 0usize;
    let (mut rounds, mut fixes) = (0u32, 0u32);

    loop {
        let lead = runner.run(
            &req.lead,
            prompt.clone(),
            Some(lead_session.clone()).filter(|s| !s.is_empty()),
            req.cancel.clone(),
        );
        let outcome = tokio::select! {
            biased;
            _ = req.cancel.cancelled() => {
                return Err(TurnError::new(crate::provider::TurnCode::Cancelled, "The orchestration was cancelled."));
            }
            outcome = lead => outcome?,
        };
        if let Some(session) = outcome.session.clone() {
            lead_session = session;
        }
        if !outcome.ok {
            return Err(TurnError::new(crate::provider::TurnCode::Cli, outcome.error));
        }

        let delegated = match parse_delegate(&outcome.text, &known) {
            Delegate::None => return Ok(lead_session),
            Delegate::Invalid(reason) => {
                if rounds >= MAX_ROUNDS {
                    prompt = "Delegation limit reached. Give the final answer now without a dcode-delegate block.".into();
                    let _ = runner.run(&req.lead, prompt, Some(lead_session.clone()), req.cancel.clone()).await?;
                    return Ok(lead_session);
                }
                if fixes >= MAX_FIXES {
                    prompt = "The delegation block is still invalid. Give the final answer now without a \
dcode-delegate block."
                        .into();
                    let _ = runner.run(&req.lead, prompt, Some(lead_session.clone()), req.cancel.clone()).await?;
                    return Ok(lead_session);
                }
                fixes += 1;
                prompt = format!("Delegation error: {reason}. Fix the block or answer without it.");
                continue;
            }
            Delegate::Tasks(tasks) => {
                if rounds >= MAX_ROUNDS {
                    prompt = "Delegation limit reached. Give the final answer now without a dcode-delegate block.".into();
                    let _ = runner.run(&req.lead, prompt, Some(lead_session.clone()), req.cancel.clone()).await?;
                    return Ok(lead_session);
                }
                tasks
            }
        };
        fixes = 0;
        rounds += 1;

        let frame: Vec<DelegateTask> = delegated
            .iter()
            .map(|(worker, task)| {
                tasks_run += 1;
                DelegateTask {
                    id: format!("t{tasks_run}"),
                    worker: worker.clone(),
                    label: by_id.get(worker).map(Member::display).unwrap_or_else(|| worker.clone()),
                    task: task.clone(),
                }
            })
            .collect();
        emit(AgentEvent::Delegate { round: rounds, tasks: frame.clone() });

        let results = run_workers(runner.clone(), &req, &by_id, &frame, &emit).await;

        let mut report = String::from("Worker results:\n\n");
        for (index, task) in frame.iter().enumerate() {
            if index > 0 {
                report.push_str("\n\n");
            }
            let outcome = &results[index];
            let mut text = tail(&outcome.text, RESULT_CHARS);
            if !outcome.ok && !outcome.error.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&format!("Error: {}", outcome.error));
            }
            if text.is_empty() {
                text.push_str("(no output)");
            }
            report.push_str(&format!(
                "<result task={:?} worker={:?} ok=\"{}\">\n{text}\n</result>",
                task.id,
                task.worker,
                outcome.ok && outcome.error.is_empty()
            ));
        }
        report.push_str("\n\nDelegate again or give the final answer to the user.");
        prompt = report;
    }
}

async fn run_workers(
    runner: Arc<dyn MemberRunner>,
    req: &Orchestration,
    by_id: &BTreeMap<String, Member>,
    frame: &[DelegateTask],
    emit: &(impl Fn(AgentEvent) + Send + Sync),
) -> Vec<MemberOutcome> {
    let mut results = vec![MemberOutcome::default(); frame.len()];
    let semaphore = Arc::new(tokio::sync::Semaphore::new(PARALLEL));
    let mut handles = Vec::new();
    for (index, task) in frame.iter().enumerate() {
        let Some(member) = by_id.get(&task.worker).cloned() else { continue };
        let prompt = worker_prompt(&req.worker_preamble, &task.task);
        let runner = runner.clone();
        let permit = semaphore.clone();
        let task_id = task.id.clone();
        let cancel = req.cancel.clone();
        handles.push(tokio::spawn(async move {
            let outcome = tokio::select! {
                biased;
                _ = cancel.cancelled() => Err(TurnError::new(crate::provider::TurnCode::Cancelled, "The orchestration was cancelled.")),
                permit = permit.acquire() => {
                    let _permit = permit;
                    runner.run(&member, prompt, None, cancel.clone()).await
                }
            };
            (index, task_id, outcome)
        }));
    }
    for handle in handles {
        let Ok((index, task_id, outcome)) = handle.await else { continue };
        let entry = match outcome {
            Ok(mut value) => {
                if !value.text.is_empty() {
                    emit(AgentEvent::TaskText { task: task_id.clone(), delta: value.text.clone() });
                }
                value.ok = true;
                value
            }
            Err(error) => {
                emit(AgentEvent::Error { message: format!("{task_id}: {error}") });
                MemberOutcome { ok: false, error: error.to_string(), ..Default::default() }
            }
        };
        emit(AgentEvent::TaskDone {
            task: task_id,
            ok: entry.ok && entry.error.is_empty(),
            session: entry.session.clone(),
        });
        results[index] = entry;
    }
    results
}


/// Claude has no provider driver; it runs on the session manager, which streams the turn's events.
async fn run_claude(
    runner: &ProviderRunner,
    member: &Member,
    prompt: String,
    session: Option<String>,
    cancel: CancellationToken,
) -> Result<MemberOutcome, TurnError> {
    let config = crate::types::SessionConfig {
        session_id: session.clone().unwrap_or_default(),
        started: session.is_some(),
        model: Some(member.model.clone()).filter(|m| !m.is_empty()),
        cwd: Some(runner.cwd.clone().into()).filter(|c: &std::path::PathBuf| !c.as_os_str().is_empty()),
        ..Default::default()
    };
    let session_arc = runner
        .manager
        .get_or_create(config)
        .await
        .map_err(|e| TurnError::new(crate::provider::TurnCode::Cli, e.to_string()))?;
    let (mut events, turn_cancel) = {
        let mut guard = session_arc.lock().await;
        guard
            .send_message(&prompt)
            .await
            .map_err(|e| TurnError::new(crate::provider::TurnCode::Cli, e.to_string()))?
    };
    let mut text = String::new();
    let mut error = None;
    loop {
        let event = tokio::select! {
            biased;
            _ = cancel.cancelled() => {
                turn_cancel.cancel();
                return Err(TurnError::new(crate::provider::TurnCode::Cancelled, "The orchestration was cancelled."));
            }
            event = events.recv() => event,
        };
        let Some(event) = event else { break };
        match event {
            AgentEvent::TextDelta { delta } => text.push_str(&delta),
            AgentEvent::Error { message } => error = Some(message),
            AgentEvent::Done { .. } => break,
            _ => {}
        }
    }
    match error {
        Some(message) => Ok(MemberOutcome { text, ok: false, error: message, session }),
        None => Ok(MemberOutcome { text, ok: true, error: String::new(), session }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn member(id: &str, provider: &str) -> Member {
        Member { id: id.into(), label: String::new(), provider: provider.into(), model: String::new() }
    }

    #[test]
    fn delegate_block_parses_tasks() {
        let text = "plan\n```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"do X\"}]}\n```";
        assert_eq!(parse_delegate(text, &["w1".into()]), Delegate::Tasks(vec![("w1".into(), "do X".into())]));
    }

    #[test]
    fn a_plain_answer_is_not_a_delegation() {
        assert_eq!(parse_delegate("just answering", &["w1".into()]), Delegate::None);
    }

    #[test]
    fn bad_blocks_are_reported_not_silently_dropped() {
        let cases = [
            "```dcode-delegate\n{nope}\n```",
            "```dcode-delegate\n{\"tasks\":[]}\n```",
            "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w9\",\"task\":\"x\"}]}\n```",
            "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\" \"}]}\n```",
            "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"x\"}]",
        ];
        for text in cases {
            assert!(matches!(parse_delegate(text, &["w1".into()]), Delegate::Invalid(_)), "{text}");
        }
    }

    /// Replies come from a script; the last one repeats so a runaway loop still terminates.
    struct Scripted {
        replies: Mutex<Vec<String>>,
        calls: Mutex<Vec<String>>,
    }

    impl Scripted {
        fn new(replies: &[&str]) -> Arc<Self> {
            Arc::new(Self {
                replies: Mutex::new(replies.iter().map(|r| r.to_string()).collect()),
                calls: Mutex::new(Vec::new()),
            })
        }
    }

    impl MemberRunner for Scripted {
        fn run<'a>(
            &'a self,
            member: &'a Member,
            prompt: String,
            session: Option<String>,
            _cancel: CancellationToken,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<MemberOutcome, TurnError>> + Send + 'a>>
        {
            Box::pin(async move {
                self.calls.lock().unwrap().push(format!("{}:{}", member.id, prompt));
                if member.id != "lead" {
                    // Only the lead is scripted; a worker always answers so it never eats a lead reply.
                    return Ok(MemberOutcome { text: "did it".into(), ok: true, error: String::new(), session });
                }
                let text = {
                    let mut replies = self.replies.lock().unwrap();
                    if replies.len() > 1 { replies.remove(0) } else { replies[0].clone() }
                };
                Ok(MemberOutcome { text, ok: true, error: String::new(), session: Some(session.unwrap_or_default()) })
            })
        }
    }

    fn request(replies: &[&str]) -> (Arc<Scripted>, Orchestration) {
        let runner = Scripted::new(replies);
        let orchestration = Orchestration {
            cwd: "/tmp".into(),
            prompt: "ship it".into(),
            preamble: String::new(),
            worker_preamble: "rules".into(),
            lead: member("lead", "claude"),
            workers: vec![member("w1", "claude")],
            session: "s1".into(),
            cancel: CancellationToken::new(),
        };
        (runner, orchestration)
    }

    #[tokio::test]
    async fn a_round_delegates_then_the_lead_finishes() {
        let (runner, orchestration) = request(&[
            "plan\n```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"edit a.txt\"}]}\n```",
            "done, w1 edited a.txt",
        ]);
        let events = Mutex::new(Vec::new());
        let session = run(runner.clone(), orchestration, |e| events.lock().unwrap().push(e)).await.unwrap();
        assert_eq!(session, "s1");

        let events = events.into_inner().unwrap();
        let delegated = events.iter().find_map(|e| match e {
            AgentEvent::Delegate { tasks, .. } => Some(tasks.clone()),
            _ => None,
        }).expect("delegate event");
        assert_eq!(delegated.len(), 1);
        assert_eq!(delegated[0].id, "t1");
        assert_eq!(delegated[0].label, "claude · default");
        assert!(events.iter().any(|e| matches!(e, AgentEvent::TaskText { task, .. } if task == "t1")));
        assert!(events.iter().any(|e| matches!(e, AgentEvent::TaskDone { task, ok: true, .. } if task == "t1")));

        let calls = runner.calls.lock().unwrap();
        assert!(calls[0].starts_with("lead:"));
        assert!(calls.iter().any(|c| c.starts_with("w1:rules")));
        assert!(calls.last().unwrap().contains("Worker results:"));
    }

    #[tokio::test]
    async fn an_invalid_block_is_sent_back_before_another_round() {
        let (runner, orchestration) = request(&[
            "```dcode-delegate\n{oops}\n```",
            "never mind",
        ]);
        run(runner.clone(), orchestration, |_| {}).await.unwrap();
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(calls[1].contains("Delegation error:"));
    }

    /// The lead delegates on its first turn, then every member waits for the cancel token.
    struct CancelAfterDelegate {
        lead_turns: Mutex<usize>,
        worker_started: Mutex<bool>,
    }

    impl MemberRunner for CancelAfterDelegate {
        fn run<'a>(
            &'a self,
            member: &'a Member,
            _prompt: String,
            _session: Option<String>,
            cancel: CancellationToken,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<MemberOutcome, TurnError>> + Send + 'a>>
        {
            Box::pin(async move {
                if member.id == "lead" {
                    let first = {
                        let mut turns = self.lead_turns.lock().unwrap();
                        *turns += 1;
                        *turns == 1
                    };
                    if first {
                        return Ok(MemberOutcome {
                            text: "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"edit a.txt\"}]}\n```".into(),
                            ok: true,
                            error: String::new(),
                            session: Some("lead-1".into()),
                        });
                    }
                } else {
                    *self.worker_started.lock().unwrap() = true;
                }
                cancel.cancelled().await;
                Err(TurnError::new(crate::provider::TurnCode::Cancelled, "cancelled"))
            })
        }
    }

    #[tokio::test]
    async fn cancelling_kills_the_workers_and_the_round_loop() {
        let runner = Arc::new(CancelAfterDelegate { lead_turns: Mutex::new(0), worker_started: Mutex::new(false) });
        let (_, orchestration) = request(&["unused"]);
        let cancel = orchestration.cancel.clone();
        let events = Mutex::new(Vec::new());
        let task = tokio::spawn(async move { run(runner.clone(), orchestration, |e| events.lock().unwrap().push(e)).await });
        for _ in 0..100 {
            if task.is_finished() { break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        // the delegate frame scheduled a worker; cancel while it is waiting
        cancel.cancel();
        let result = tokio::time::timeout(std::time::Duration::from_secs(2), task).await.expect("run stops").unwrap();
        assert!(result.is_err(), "a cancelled orchestration reports an error");
    }

    #[tokio::test]
    async fn the_loop_stops_after_the_round_limit() {
        let delegation = "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"again\"}]}\n```";
        let (runner, orchestration) = request(&[delegation, delegation, delegation, delegation, delegation, delegation, delegation, "final"]);
        run(runner.clone(), orchestration, |_| {}).await.unwrap();
        let calls = runner.calls.lock().unwrap();
        // five rounds of work, each followed by a lead turn, then the closing turn
        assert!(calls.iter().filter(|c| c.starts_with("lead:")).count() <= (MAX_ROUNDS + 2) as usize);
        assert!(calls.last().unwrap().contains("Delegation limit") || calls.last().unwrap().contains("Worker results"));
    }

    #[tokio::test]
    async fn a_broken_block_is_fixed_without_running_a_round() {
        let (runner, orchestration) = request(&[
            "```dcode-delegate\n{oops}\n```",
            "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"edit\"}]}\n```",
            "done",
        ]);
        let events = Mutex::new(Vec::new());
        run(runner.clone(), orchestration, |e| events.lock().unwrap().push(e)).await.unwrap();
        let events = events.into_inner().unwrap();
        let rounds: Vec<u32> = events
            .iter()
            .filter_map(|e| match e {
                AgentEvent::Delegate { round, .. } => Some(*round),
                _ => None,
            })
            .collect();
        assert_eq!(rounds, vec![1], "the fixed block runs round 1, not round 2");
        let calls = runner.calls.lock().unwrap();
        assert!(calls.iter().any(|c| c.starts_with("lead:Delegation error:")));
        assert!(calls.iter().any(|c| c.starts_with("w1:")));
    }

    #[tokio::test]
    async fn a_third_broken_block_makes_the_lead_answer_without_one() {
        let bad = "```dcode-delegate\n{oops}\n```";
        let (runner, orchestration) = request(&[bad, bad, bad, "final"]);
        run(runner.clone(), orchestration, |_| {}).await.unwrap();
        let calls = runner.calls.lock().unwrap();
        assert_eq!(calls.len(), 4, "{calls:?}");
        assert!(calls[2].contains("Delegation error:"));
        assert!(calls[3].contains("delegation block is still invalid"));
    }

    #[tokio::test]
    async fn the_round_limit_counts_only_rounds_that_run_workers() {
        let delegation = "```dcode-delegate\n{\"tasks\":[{\"worker\":\"w1\",\"task\":\"go\"}]}\n```";
        // one broken block, then five delegations: the fixes must not make a sixth delegation hit the limit early
        let (runner, orchestration) = request(&["```dcode-delegate\n{oops}\n```", delegation, delegation, delegation, delegation, delegation, delegation, "final"]);
        run(runner.clone(), orchestration, |_| {}).await.unwrap();
        let calls = runner.calls.lock().unwrap();
        let worker_calls = calls.iter().filter(|c| c.starts_with("w1:")).count();
        assert_eq!(worker_calls, MAX_ROUNDS as usize, "{calls:?}");
        assert!(calls.last().unwrap().contains("Delegation limit"), "{calls:?}");
    }

    #[test]
    fn the_lead_is_told_not_to_change_the_project_and_to_hand_failed_tasks_back() {
        let text = instructions(&[member("w1", "claude")]);
        assert!(text.contains("You must NOT edit"), "{text}");
        assert!(text.contains("ok=\"false\""), "{text}");
        assert!(text.contains("Never close the job"), "{text}");
        assert!(text.contains("At most 5 delegation rounds."), "{text}");
    }
}
