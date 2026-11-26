#![allow(clippy::unwrap_used)]

use axum::http::StatusCode;
use dlabs_db::DbPool;
use dlabs_http::workspace::workflow_relay::{self, HandoverMailbox, MailboxFuture};
use dlabs_http::{AppState, create_app};
use serde_json::{Value, json};
use sqlx::Row;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::net::TcpListener;

#[derive(Default)]
struct FakeMailbox {
    sent: Mutex<Vec<(String, String, Value)>>,
    fails: AtomicBool,
}

impl HandoverMailbox for FakeMailbox {
    fn send(&self, to: String, msg_type: String, _id: String, payload: Value) -> MailboxFuture {
        let result = if self.fails.load(Ordering::SeqCst) {
            Err("p2pd is down".to_string())
        } else {
            self.sent.lock().unwrap().push((to, msg_type, payload));
            Ok(())
        };
        Box::pin(async move { result })
    }
}

struct Harness {
    base: String,
    client: reqwest::Client,
    state: AppState,
    pool: DbPool,
    mailbox: Arc<FakeMailbox>,
    peer: String,
    _tmp: tempfile::TempDir,
}

impl Harness {
    async fn new() -> Self {
        Self::with_gate(None).await
    }

    async fn with_gate(gate: Option<workflow_relay::HandoverGate>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let pool = DbPool::connect(tmp.path().join("db.sqlite")).await.unwrap();
        dlabs_db::migrate(&pool).await.unwrap();
        let mailbox = Arc::new(FakeMailbox::default());
        let mut state = AppState::new()
            .with_db_pool(pool.clone())
            .with_handover_mailbox(mailbox.clone());
        if let Some(gate) = gate {
            state = state.with_handover_gate(gate);
        }
        let peer = "b".repeat(64);
        state.p2p_service().add_contact(peer.clone(), true, Some("Rina".to_string()));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let app = create_app(state.clone());
        tokio::spawn(async move {
            let _ = dlabs_http::run_server(listener, app).await;
        });
        Self { base, client: reqwest::Client::new(), state, pool, mailbox, peer, _tmp: tmp }
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        let resp = self.client.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        let status = StatusCode::from_u16(resp.status().as_u16()).unwrap();
        (status, resp.json().await.unwrap_or(Value::Null))
    }

    async fn make(&self, assignees: Value) -> String {
        let (status, body) = self.post("/api/workspace/workflows", json!({ "title": "Plan", "assignees": assignees })).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["workflow"]["uuid"].as_str().unwrap().to_string()
    }

    async fn advance(&self, uuid: &str) {
        let (status, _) = self.post(&format!("/api/workspace/workflows/{uuid}/advance"), json!({ "summary": "ok" })).await;
        assert_eq!(status, StatusCode::OK);
    }

    async fn mail(&self, msg_type: &str, payload: Value, sender: Option<&str>) {
        let frame = json!({
            "type": "mailbox", "app": "dagent", "msg_type": msg_type, "id": "m",
            "sender": sender.unwrap_or(&self.peer), "payload": payload.to_string(),
        });
        workflow_relay::handle_inbound(&self.state, &frame).await;
    }

    fn sent(&self) -> Vec<(String, String, Value)> {
        self.mailbox.sent.lock().unwrap().clone()
    }

    async fn tasks(&self) -> Vec<(String, Value)> {
        sqlx::query("SELECT status, metadata FROM workspace_tasks ORDER BY id")
            .fetch_all(self.pool.inner())
            .await
            .unwrap()
            .iter()
            .map(|r| {
                let meta: Option<String> = r.try_get("metadata").unwrap();
                (r.try_get("status").unwrap(), meta.and_then(|m| serde_json::from_str(&m).ok()).unwrap_or(Value::Null))
            })
            .collect()
    }

    async fn workflow(&self, uuid: &str) -> (i64, Vec<Value>) {
        let row = sqlx::query("SELECT current_step_index, steps FROM workspace_workflows WHERE uuid = ?")
            .bind(uuid)
            .fetch_one(self.pool.inner())
            .await
            .unwrap();
        let steps: String = row.try_get("steps").unwrap();
        (row.try_get("current_step_index").unwrap(), serde_json::from_str(&steps).unwrap())
    }
}

#[tokio::test]
async fn sends_the_next_step_to_its_trusted_assignee() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "backend": "rina" })).await;
    assert!(h.sent().is_empty());
    h.advance(&wf).await;

    let sent = h.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, h.peer);
    assert_eq!(sent[0].1, "task_handover");
    assert_eq!(sent[0].2["workflow"]["role"], "backend");
    let tasks = h.tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].0, "in_progress");
}

#[tokio::test]
async fn sends_the_first_step_on_creation_when_it_has_an_assignee() {
    let h = Harness::new().await;
    h.make(json!({ "architect": h.peer })).await;
    let sent = h.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].2["workflow"]["step_index"], 0);
}

#[tokio::test]
async fn passes_a_completed_step_on_to_the_next_assignee_once() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "architect": h.peer, "backend": h.peer })).await;
    let handover = h.sent()[0].2["handover_id"].clone();
    let done = json!({ "handover_id": handover, "workflow_uuid": wf, "result": {} });
    h.mail("task_step_completed", done.clone(), None).await;
    h.mail("task_handover_ack", json!({ "handover_id": handover }), None).await;
    h.mail("task_step_completed", done, None).await;

    let sent = h.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].2["workflow"]["role"], "backend");
    assert_eq!(h.workflow(&wf).await.0, 1);
    assert_eq!(h.tasks().await[0].1["p2p_delegated"]["status"], "completed");
}

#[tokio::test]
async fn ignores_step_completion_from_another_or_unknown_node() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "architect": h.peer })).await;
    let handover = h.sent()[0].2["handover_id"].clone();
    let done = json!({ "handover_id": handover, "workflow_uuid": wf, "result": {} });
    let other = "d".repeat(64);
    h.state.p2p_service().add_contact(other.clone(), true, None);
    h.mail("task_step_completed", done.clone(), Some(&other)).await;
    h.mail("task_step_completed", done.clone(), Some(&"e".repeat(64))).await;
    h.state.p2p_service().remove_contact(&h.peer);
    h.mail("task_step_completed", done, None).await;

    assert_eq!(h.workflow(&wf).await.0, 0);
    assert_eq!(h.tasks().await[0].0, "in_progress");
}

#[tokio::test]
async fn keeps_one_local_card_without_assignee_and_closes_it_on_advance() {
    let h = Harness::new().await;
    let wf = h.make(json!({})).await;
    h.advance(&wf).await;
    let tasks = h.tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].0, "todo");
    h.advance(&wf).await;

    let tasks = h.tasks().await;
    assert_eq!(tasks[0].0, "done");
    assert_eq!(tasks.iter().filter(|t| t.0 == "todo").count(), 1);
}

#[tokio::test]
async fn keeps_one_local_card_when_the_send_fails() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "backend": h.peer })).await;
    h.mailbox.fails.store(true, Ordering::SeqCst);
    h.advance(&wf).await;

    let tasks = h.tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].0, "todo");
    let (idx, steps) = h.workflow(&wf).await;
    assert!(steps[idx as usize]["assignee_peer_id"].is_null());
}

#[tokio::test]
async fn does_not_send_to_a_contact_that_is_no_longer_trusted() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "backend": h.peer })).await;
    h.state.p2p_service().add_contact(h.peer.clone(), false, Some("Rina".to_string()));
    h.advance(&wf).await;

    assert!(h.sent().is_empty());
    assert_eq!(h.tasks().await[0].0, "todo");
}

#[tokio::test]
async fn refuses_an_untrusted_assignee_and_an_unknown_role() {
    let h = Harness::new().await;
    let (status, _) = h.post("/api/workspace/workflows", json!({ "title": "x", "assignees": { "sales": h.peer } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    h.state.p2p_service().add_contact(h.peer.clone(), false, None);
    let (status, _) = h.post("/api/workspace/workflows", json!({ "title": "x", "assignees": { "backend": h.peer } })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM workspace_workflows").fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn takes_a_refused_step_back_only_on_the_word_of_its_recipient() {
    let h = Harness::new().await;
    let wf = h.make(json!({ "architect": h.peer })).await;
    let handover = json!({ "handover_id": h.sent()[0].2["handover_id"], "reason": "not_member" });
    h.mail("task_handover_reject", handover.clone(), Some(&"d".repeat(64))).await;
    assert_eq!(h.tasks().await[0].0, "in_progress");

    h.mail("task_handover_reject", handover.clone(), None).await;
    h.mail("task_handover_ack", handover.clone(), None).await;
    let mut done = handover;
    done["workflow_uuid"] = json!(wf);
    h.mail("task_step_completed", done, None).await;

    let tasks = h.tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].0, "todo");
    assert_eq!(tasks[0].1["p2p_delegated"]["status"], "rejected");
    assert_eq!(tasks[0].1["p2p_delegated"]["reject_reason"], "not_member");
    let (idx, steps) = h.workflow(&wf).await;
    assert_eq!(idx, 0);
    assert!(steps[0]["assignee_peer_id"].is_null());
}

#[tokio::test]
async fn ignores_a_refusal_after_the_handover_was_acknowledged() {
    let h = Harness::new().await;
    h.make(json!({ "architect": h.peer })).await;
    let handover = json!({ "handover_id": h.sent()[0].2["handover_id"] });
    h.mail("task_handover_ack", handover.clone(), None).await;
    h.mail("task_handover_reject", handover, None).await;

    assert_eq!(h.tasks().await[0].1["p2p_delegated"]["status"], "acknowledged");
}

fn handover(id: &str) -> Value {
    json!({
        "handover_id": id,
        "title": "Build the API",
        "description": "endpoints",
        "priority": "high",
        "tags": ["frontend"],
        "instructions": "follow the spec",
        "workflow": { "workflow_uuid": "wf-1", "step_id": "step_1", "step_index": 0, "total_steps": 4, "role": "frontend" },
        "artifacts": [],
        "origin": { "endpoint_id": "b".repeat(64), "agent_name": "Architect", "agent_role": "architect" },
    })
}

#[tokio::test]
async fn stores_a_handover_from_a_known_contact_and_acks_it_once() {
    let h = Harness::new().await;
    h.mail("task_handover", handover("h1"), None).await;
    h.mail("task_handover", handover("h1"), None).await;

    let tasks = h.tasks().await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].0, "todo");
    let provenance = &tasks[0].1["p2p_provenance"];
    assert_eq!(provenance["origin_endpoint_id"], h.peer);
    assert_eq!(provenance["origin_agent_role"], "architect");
    assert_eq!(provenance["workflow"]["role"], "frontend");
    let row = sqlx::query("SELECT title, priority, tags FROM workspace_tasks").fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(row.try_get::<String, _>("title").unwrap(), "[Handover: frontend] Build the API");
    assert_eq!(row.try_get::<String, _>("priority").unwrap(), "high");
    let tags: Vec<String> = serde_json::from_str(&row.try_get::<String, _>("tags").unwrap()).unwrap();
    assert_eq!(tags, ["frontend", "p2p", "handover", "workflow"]);

    let sent = h.sent();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|(to, kind, p)| to == &h.peer && kind == "task_handover_ack" && p["handover_id"] == "h1"));
}

#[tokio::test]
async fn ignores_a_handover_from_an_unknown_sender() {
    let h = Harness::new().await;
    h.mail("task_handover", handover("h1"), Some(&"e".repeat(64))).await;
    assert!(h.tasks().await.is_empty());
    assert!(h.sent().is_empty());
}

#[tokio::test]
async fn tells_the_sender_when_a_handover_is_refused() {
    let gate: workflow_relay::HandoverGate = Arc::new(|_| Some("not_member".to_string()));
    let h = Harness::with_gate(Some(gate)).await;
    h.mail("task_handover", json!({ "handover_id": "h1", "title": "x" }), None).await;

    let sent = h.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, "task_handover_reject");
    assert_eq!(sent[0].2, json!({ "handover_id": "h1", "reason": "not_member" }));
    assert!(h.tasks().await.is_empty());
}

#[tokio::test]
async fn completing_a_handed_over_card_tells_its_sender_once() {
    let h = Harness::new().await;
    h.mail("task_handover", handover("h9"), None).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM workspace_tasks").fetch_one(h.pool.inner()).await.unwrap();

    for status in ["done", "todo", "done"] {
        let resp = h.client.put(format!("{}/api/tasks/{id}", h.base)).json(&json!({ "status": status })).send().await.unwrap();
        assert!(resp.status().is_success(), "{}", resp.status());
    }
    let resp = h.client.post(format!("{}/api/tasks/{id}/toggle", h.base)).json(&json!({})).send().await.unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    let resp = h.client.post(format!("{}/api/tasks/{id}/toggle", h.base)).json(&json!({})).send().await.unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());

    let done: Vec<_> = h.sent().into_iter().filter(|(_, kind, _)| kind == "task_step_completed").collect();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].0, h.peer);
    assert_eq!(done[0].2["workflow_uuid"], "wf-1");
    assert_eq!(done[0].2["step_id"], "step_1");
    assert_eq!(done[0].2["handover_id"], "h9");
    assert!(h.tasks().await[0].1["p2p_provenance"]["step_completed_notified_at"].is_string());
}

#[tokio::test]
async fn completing_a_plain_handover_card_reports_nothing() {
    let h = Harness::new().await;
    let mut plain = handover("h2");
    plain["workflow"] = Value::Null;
    h.mail("task_handover", plain, None).await;
    let id: i64 = sqlx::query_scalar("SELECT id FROM workspace_tasks").fetch_one(h.pool.inner()).await.unwrap();
    h.client.post(format!("{}/api/tasks/{id}/toggle", h.base)).json(&json!({})).send().await.unwrap();

    assert!(h.sent().iter().all(|(_, kind, _)| kind != "task_step_completed"));
}
