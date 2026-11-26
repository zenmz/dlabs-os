#![allow(clippy::unwrap_used)]

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use dlabs_agent_mesh::registry::CapabilityHandler;
use dlabs_agent_mesh::{AgentCard, Capability, HandlerOutput, MeshConfig, MeshNode, Mode, ProjectRef};
use dlabs_http::workspace::workflow_relay::{self, HandoverMailbox, MailboxFuture};
use dlabs_http::{AppState, create_app};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

const SELF: &str = "a4000000000000000000000000000000000000000000000000000000000000a4";
const MEMBER: &str = "b4000000000000000000000000000000000000000000000000000000000000b4";
const CONTACT: &str = "c4000000000000000000000000000000000000000000000000000000000000c4";

#[derive(Default)]
struct FakeNode {
    sent: Mutex<Vec<(String, String, Value)>>,
}

#[async_trait::async_trait]
impl MeshNode for FakeNode {
    fn endpoint_id(&self) -> String {
        SELF.to_string()
    }

    async fn send(&self, to: &str, _app: &str, msg_type: &str, _id: &str, payload: &Value) -> Result<(), String> {
        self.sent.lock().unwrap().push((to.to_string(), msg_type.to_string(), payload.clone()));
        Ok(())
    }

    async fn contacts(&self) -> Result<Vec<String>, String> {
        Ok(vec![MEMBER.to_string(), CONTACT.to_string()])
    }

    async fn broadcast(&self, _channel: &str, _event: &str, _data: &Value) {}
}

#[derive(Default)]
struct FakeMailbox {
    sent: Mutex<Vec<(String, String, Value)>>,
}

impl HandoverMailbox for FakeMailbox {
    fn send(&self, to: String, msg_type: String, _id: String, payload: Value) -> MailboxFuture {
        self.sent.lock().unwrap().push((to, msg_type, payload));
        Box::pin(async { Ok(()) })
    }
}

struct Harness {
    app: Router,
    state: AppState,
    mailbox: Arc<FakeMailbox>,
    node: Arc<FakeNode>,
    _root: tempfile::TempDir,
}

fn manifest(root: &Path, dir: &str, manifest: Value) {
    std::fs::create_dir_all(root.join(dir)).unwrap();
    std::fs::write(root.join(dir).join("manifest.json"), manifest.to_string()).unwrap();
}

fn project() -> ProjectRef {
    ProjectRef::new("dproject", "uid-1", SELF).unwrap()
}

impl Harness {
    async fn new(enabled: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        manifest(root.path(), "plugins/Scoped", json!({ "slug": "scoped", "name": "Scoped", "sdk": "^1.0", "permissions": ["p2p.contacts"] }));
        manifest(root.path(), "widgets/Mesh", json!({ "slug": "mesh-user", "name": "Mesh", "sdk": "^1.1", "permissions": ["agents.mesh"] }));
        let pool = dlabs_db::DbPool::connect(root.path().join("core.sqlite")).await.unwrap();
        dlabs_db::migrate(&pool).await.unwrap();
        let mut config = dlabs_config::Config::for_data_dir(root.path().to_path_buf());
        config.workspace_root = root.path().to_path_buf();
        let mailbox = Arc::new(FakeMailbox::default());
        let state = AppState::new().with_config(Arc::new(config)).with_db_pool(pool).with_handover_mailbox(mailbox.clone());
        for peer in [MEMBER, CONTACT] {
            state.p2p_service().add_contact(peer.to_string(), true, None);
        }
        let node = Arc::new(FakeNode::default());
        let state = dlabs_http::agent_mesh::attach(state, node.clone(), MeshConfig { enabled, async_max_minutes: 240 }).await;
        assert!(state.agent_mesh.is_some() && state.handover_gate.is_some());
        Self { app: create_app(state.clone()), state, mailbox, node, _root: root }
    }

    fn mesh(&self) -> &dlabs_agent_mesh::AgentMesh {
        self.state.agent_mesh.as_deref().unwrap()
    }

    async fn share(&self) {
        let members = json!([{ "endpoint_id": MEMBER, "display_name": "M" }]);
        self.mesh().roster_publish(&project(), "DLabsOS", None, &members).await.unwrap();
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>, package: Option<&str>) -> (StatusCode, Value) {
        let mut req = Request::builder().method(method).uri(path).header("x-dlabsos-request", "1").header("content-type", "application/json");
        if let Some(slug) = package {
            req = req.header("x-dlabsos-package", slug);
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let response = self.app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, None, None).await
    }

    async fn tasks(&self) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM workspace_tasks").fetch_one(self.mesh().pool().inner()).await.unwrap()
    }
}

#[tokio::test]
async fn serves_every_owner_route_the_frontend_calls() {
    let h = Harness::new(true).await;
    h.share().await;

    for path in [
        "/api/agent-mesh/queue",
        "/api/agent-mesh/requests",
        "/api/agent-mesh/audit?decision=denied",
        "/api/agent-mesh/repo-bindings",
        "/api/agent-mesh/schedule/sources",
        "/api/agent-mesh/tasks",
        "/api/agent-mesh/tasks/outbox",
        "/api/agent-mesh/threads",
        "/api/agent-mesh/threads?state=live",
    ] {
        let (status, body) = h.get(path).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert!(body["items"].is_array(), "{path}: {body}");
    }

    let (status, body) = h.get("/api/agent-mesh/overrides").await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "denied": [] })));
    let (status, body) = h.call(Method::PUT, &format!("/api/agent-mesh/overrides/{CONTACT}"), Some(json!({ "deny": true })), None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "endpoint_id": CONTACT, "deny": true })));
    assert_eq!(h.get("/api/agent-mesh/overrides").await.1, json!({ "denied": [CONTACT] }));
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/overrides/nope", Some(json!({ "deny": true })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_endpoint")));

    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/private", Some(json!({ "project_ref": project().to_value(), "private": true })), None).await;
    assert_eq!((status, body["private"].as_bool()), (StatusCode::OK, Some(true)));
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/private", Some(json!({ "project_ref": { "provider": "x" } })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_project")));

    let repos = h.get("/api/agent-mesh/repo-bindings").await.1;
    assert_eq!(repos["items"][0]["title"], "DLabsOS");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/repo-bindings", Some(json!({ "project_ref": project().to_value(), "path": path })), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["bound"].is_string());
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/repo-bindings", Some(json!({ "project_ref": project().to_value(), "path": "/no/such/dir" })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_path")));
    let (status, body) = h.call(Method::DELETE, "/api/agent-mesh/repo-bindings", Some(json!({ "project_ref": project().to_value() })), None).await;
    assert_eq!((status, body["bound"].clone()), (StatusCode::OK, Value::Null));

    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/presence", Some(json!({ "status": "busy", "until": "2999-01-01T00:00:00+00:00" })), None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["manual"]["status"], "busy");
    assert_eq!(h.get("/api/agent-mesh/presence").await.1["manual"]["status"], "busy");
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/presence", Some(json!({ "status": "asleep" })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_presence")));
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/presence", Some(json!({ "status": "busy", "until": "soon" })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_time")));
    let (status, body) = h.call(Method::PUT, "/api/agent-mesh/presence", Some(json!({ "status": null })), None).await;
    assert_eq!((status, body["manual"].clone()), (StatusCode::OK, Value::Null));

    let (status, body) = h.get("/api/agent-mesh/schedule/sources/core.tasks?from=2026-11-01&to=2026-12-01").await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "status": "ok", "items": [] })));
    let (status, body) = h.get("/api/agent-mesh/schedule/sources/core.tasks").await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_time")));

    let (status, body) = h.call(Method::POST, "/api/agent-mesh/queue/corr-0001/approve", Some(json!({ "sender": MEMBER })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::CONFLICT, Some("agent_mesh.not_pending")));
    let (status, body) = h.call(Method::POST, "/api/agent-mesh/queue/corr-0001/reject", Some(json!({ "sender": "x" })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_endpoint")));
    let (status, body) = h.call(Method::POST, "/api/agent-mesh/tasks/7/handover", Some(json!({ "confirm": true })), None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::CONFLICT, Some("agent_mesh.not_pending")));
    let (status, body) = h.get("/api/agent-mesh/threads/7").await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::NOT_FOUND, Some("agent_mesh.thread_not_found")));
    let (status, body) = h.call(Method::POST, "/api/agent-mesh/threads/7/stop", None, None).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::CONFLICT, Some("agent_mesh.thread_not_live")));
    let (status, body) = h.get("/api/agent-mesh/requests?before_id=missing").await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.unknown_cursor")));
}

#[tokio::test]
async fn an_action_from_a_member_is_approved_through_the_owner_api() {
    let h = Harness::new(true).await;
    h.share().await;
    let handler: CapabilityHandler =
        Arc::new(|_| Box::pin(async { Ok(HandlerOutput::Fields(json!({ "summary": "merged" }).as_object().cloned().unwrap_or_default())) }));
    h.mesh().registry.register(AgentCard::new("dproject", "DProject", vec![Capability::new("dproject.merge", Mode::Action, false, "m", handler).unwrap()])).unwrap();
    let frame = json!({
        "type": "mailbox", "app": "dagent", "msg_type": "agent.action_request", "id": "a1", "sender": MEMBER,
        "payload": json!({ "corr_id": "corr-act-1", "capability": "dproject.merge", "project_ref": project().to_value() }).to_string(),
    });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();

    let queue = h.get("/api/agent-mesh/queue").await.1;
    assert_eq!(queue["items"][0]["corr_id"], "corr-act-1");
    assert_eq!(queue["items"][0]["project_ref"], project().to_value());
    let (status, body) = h.call(Method::POST, "/api/agent-mesh/queue/corr-act-1/approve", Some(json!({ "sender": MEMBER })), None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "status": "done" })));
    let audit = h.get("/api/agent-mesh/audit?capability=dproject.merge").await.1;
    assert_eq!(audit["items"][0]["decision"], "queued");
    assert_eq!(audit["items"][0]["owner_decision"], "approved");
}

#[tokio::test]
async fn the_policy_gate_refuses_a_legacy_handover_from_a_contact_without_a_shared_project() {
    let h = Harness::new(true).await;
    h.share().await;
    let mail = |sender: &str, id: &str| {
        json!({
            "type": "mailbox", "app": "dagent", "msg_type": "task_handover", "id": id, "sender": sender,
            "payload": json!({ "handover_id": id, "title": "Task", "description": "d", "origin": {} }).to_string(),
        })
    };
    workflow_relay::handle_inbound(&h.state, &mail(CONTACT, "h-1")).await;
    assert_eq!(h.tasks().await, 0);
    let sent = h.mailbox.sent.lock().unwrap().clone();
    assert_eq!(sent[0].1, "task_handover_reject");
    assert_eq!(sent[0].2["reason"], "not_member");
    let mut audited = Value::Null;
    for _ in 0..50 {
        audited = h.get(&format!("/api/agent-mesh/audit?sender={CONTACT}")).await.1;
        if audited["items"].as_array().is_some_and(|a| !a.is_empty()) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(audited["items"][0]["kind"], "legacy_handover");
    assert_eq!(audited["items"][0]["reason"], "not_member");

    workflow_relay::handle_inbound(&h.state, &mail(MEMBER, "h-2")).await;
    assert_eq!(h.tasks().await, 1, "a member's handover lands");
}

#[tokio::test]
async fn legacy_handovers_pass_as_before_while_the_mesh_is_off() {
    let h = Harness::new(false).await;
    let frame = json!({
        "type": "mailbox", "app": "dagent", "msg_type": "task_handover", "id": "h-off", "sender": CONTACT,
        "payload": json!({ "handover_id": "h-off", "title": "Task", "origin": {} }).to_string(),
    });
    workflow_relay::handle_inbound(&h.state, &frame).await;
    assert_eq!(h.tasks().await, 1);
    assert_eq!(h.get("/api/agent-mesh/audit").await.1["items"], json!([]));
}

#[tokio::test]
async fn a_package_reads_project_progress_for_a_shared_project_through_the_sdk() {
    let h = Harness::new(true).await;
    h.share().await;
    let progress: CapabilityHandler = Arc::new(|call| {
        Box::pin(async move {
            assert!(call.caller.is_owner());
            let data = json!({ "project": { "status": "active", "progress": 40, "notes": "secret" } });
            Ok(HandlerOutput::Fields(json!({ "text": "x", "data": data }).as_object().cloned().unwrap_or_default()))
        })
    });
    let capability = Capability::new("dproject.project_progress", Mode::Read, true, "progress", progress).unwrap().peer_content(true);
    h.mesh().registry.register(AgentCard::new("dproject", "DProject", vec![capability])).unwrap();
    let pkg = Some("mesh-user");

    assert_eq!(h.call(Method::GET, "/api/sdk/v1/agent-mesh/status", None, pkg).await.1, json!({ "enabled": true }));
    let (status, shared) = h.call(Method::GET, &format!("/api/sdk/v1/agent-mesh/shared-projects/{MEMBER}"), None, pkg).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shared["items"], json!([{ "project_ref": project().to_value(), "title": "DLabsOS" }]));
    assert_eq!(h.call(Method::GET, &format!("/api/sdk/v1/agent-mesh/shared-projects/{CONTACT}"), None, pkg).await.1["items"], json!([]));
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/preflight", Some(json!({ "sender": MEMBER })), pkg).await.1, json!({ "reason": null }));

    let ask = |sender: &str| json!({ "sender": sender, "kind": "ask", "project_ref": project().to_value(), "capability": "dproject.project_progress", "args": {} });
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/decide", Some(ask(MEMBER)), pkg).await.1["outcome"], "allow");
    let refused = h.call(Method::POST, "/api/sdk/v1/agent-mesh/decide", Some(ask(CONTACT)), pkg).await.1;
    assert_eq!((refused["outcome"].as_str(), refused["reason"].as_str()), (Some("refuse"), Some("not_member")));

    let invoke = json!({ "capability": "dproject.project_progress", "args": { "project_ref": project().to_value() } });
    let (status, result) = h.call(Method::POST, "/api/sdk/v1/agent-mesh/invoke", Some(invoke), pkg).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["status"], "answered");
    assert_eq!(result["result"]["data"]["project"]["progress"], 40);

    let entry = json!({ "sender": MEMBER, "kind": "dchat_progress", "decision": "answered", "project": project().to_value(), "summary": "progress" });
    assert!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/audit", Some(entry), pkg).await.1["id"].is_i64());
    assert_eq!(h.get("/api/agent-mesh/audit?decision=answered").await.1["items"][0]["kind"], "dchat_progress");

    let (status, body) = h.call(Method::GET, "/api/sdk/v1/agent-mesh/status", None, Some("scoped")).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::FORBIDDEN, Some("sdk.capability_missing")), "gated by agents.mesh");
}

#[tokio::test]
async fn mesh_frames_reach_the_mesh_through_the_inbound_hook() {
    let h = Harness::new(true).await;
    let project = ProjectRef::new("tracker", "q", MEMBER).unwrap();
    let frame = json!({
        "type": "mailbox", "app": "droster", "msg_type": "roster", "id": "r1", "sender": MEMBER,
        "payload": json!({ "project_ref": project.to_value(), "version": 1, "title": "Q", "members": [{ "endpoint_id": SELF }] }).to_string(),
    });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    assert!(h.mesh().shares_any_project(MEMBER));
    assert!(dlabs_http::agent_mesh::mailbox_apps().contains(&"dtask"));
}

#[tokio::test]
async fn the_core_card_of_a_peer_task_reports_status_with_a_rising_seq() {
    let h = Harness::new(true).await;
    h.share().await;
    let assign = json!({ "task_ref": "t-1", "kind": "general", "title": "Spec", "project_ref": project().to_value(), "assigned_by": MEMBER });
    let frame = json!({ "type": "mailbox", "app": "dtask", "msg_type": "task.assign", "id": "x1", "sender": MEMBER, "payload": assign.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let card: i64 = sqlx::query_scalar("SELECT id FROM workspace_tasks").fetch_one(h.mesh().pool().inner()).await.unwrap();

    let (status, _) = h.call(Method::PUT, &format!("/api/tasks/{card}"), Some(json!({ "status": "in_progress" })), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = h.call(Method::POST, &format!("/api/tasks/{card}/toggle"), Some(json!({})), None).await;
    assert_eq!(status, StatusCode::OK);

    let statuses: Vec<(i64, String)> = h
        .node
        .sent
        .lock()
        .unwrap()
        .iter()
        .filter(|(to, msg_type, _)| to == MEMBER && msg_type == "task.status")
        .map(|(_, _, p)| (p["seq"].as_i64().unwrap(), p["status"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(statuses, vec![(1, "todo".into()), (2, "in_progress".into()), (3, "done".into())]);
    assert_eq!(h.get("/api/agent-mesh/tasks").await.1["items"][0]["state"], "accepted", "a card change accepts a task in review");
}

struct FakePackage {
    calls: Mutex<Vec<(String, Value)>>,
}

impl dlabs_http::agent_mesh_runtime::PackageCall for FakePackage {
    fn call(&self, method: String, input: Value) -> std::pin::Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        self.calls.lock().unwrap().push((method.clone(), input));
        let out = match method.as_str() {
            "dproject.project_progress" => json!({ "text": "40%", "data": { "project": { "progress": 40 } } }),
            "schedule:dproject.deadlines" => json!({ "items": [{ "ref": "t1", "title": "Ship", "all_day": true, "due_date": "2026-11-30", "open_intent": { "plugin": "dproject" } }] }),
            "availability" => json!({ "state": "focus", "until": "2999-01-01T00:00:00+00:00" }),
            "task:receive" => json!({ "local_ref": 7 }),
            "dcode.audit_repo" => json!({ "status": "pending" }),
            "dcode.read" => json!({ "text": "ok" }),
            _ => Value::Null,
        };
        Box::pin(async move { Ok(out) })
    }
}

struct FakeAnswerer;

#[async_trait::async_trait]
impl dlabs_agent_mesh::answering::IsolatedAnswerer for FakeAnswerer {
    async fn answer(&self, _key: &str, question: &str, context: &Value) -> Result<serde_json::Map<String, Value>, dlabs_agent_mesh::answering::AnswerError> {
        Ok(json!({ "text": format!("{question} / {}", context["scope"].as_str().unwrap_or_default()), "cost": 0.01 }).as_object().cloned().unwrap())
    }
}

fn mesh_arc(h: &Harness) -> Arc<dlabs_agent_mesh::AgentMesh> {
    h.state.agent_mesh.clone().unwrap()
}

#[tokio::test]
async fn packages_declare_capabilities_schedule_sources_and_availability() {
    let h = Harness::new(true).await;
    h.share().await;
    let package = Arc::new(FakePackage { calls: Mutex::new(Vec::new()) });
    let spec = json!({
        "agent": "dproject", "label": "DProject",
        "capabilities": [
            { "id": "dproject.project_progress", "mode": "read", "model": false, "description": "progress", "peer_content": true },
            { "id": "dproject.ask", "mode": "read", "model": true, "description": "ask", "scope": "only this project" },
        ],
        "schedule_sources": [{ "id": "dproject.deadlines", "label": "Deadlines" }],
        "availability": true,
    });
    dlabs_http::agent_mesh_runtime::register_package(&mesh_arc(&h), package.clone(), "dproject", &spec).unwrap();
    let pkg = Some("mesh-user");

    let invoke = json!({ "capability": "dproject.project_progress", "args": { "project_ref": project().to_value() } });
    let result = h.call(Method::POST, "/api/sdk/v1/agent-mesh/invoke", Some(invoke), pkg).await.1;
    assert_eq!(result["result"]["data"]["project"]["progress"], 40);
    assert_eq!(package.calls.lock().unwrap()[0].1["caller"]["peer"], Value::Null, "read as the owner");

    let items = h.get("/api/agent-mesh/schedule/sources/dproject.deadlines?from=2026-11-01&to=2026-12-01").await.1;
    assert_eq!(items["items"][0]["title"], "Ship");
    let presence = h.get("/api/agent-mesh/presence").await.1;
    assert_eq!(presence["calendar"]["state"], "focus");

    // a model capability is answered by the bound answerer within its scope
    mesh_arc(&h).set_answerer(Arc::new(FakeAnswerer));
    mesh_arc(&h).presence_clear_manual().await.unwrap();
    let frame = json!({
        "type": "mailbox", "app": "dagent", "msg_type": "agent.ask", "id": "m1", "sender": MEMBER,
        "payload": json!({ "corr_id": "corr-model-1", "capability": "dproject.ask", "project_ref": project().to_value(), "question": "status?" }).to_string(),
    });
    // the calendar focus block refuses reads; take it away for this ask
    mesh_arc(&h).set_availability(Arc::new(NoBlock));
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let answer = h.node.sent.lock().unwrap().iter().rev().find(|s| s.1 == "agent.answer").cloned().unwrap();
    assert_eq!((answer.2["status"].as_str(), answer.2["text"].as_str()), (Some("answered"), Some("status? / only this project")));
}

struct NoBlock;

#[async_trait::async_trait]
impl dlabs_agent_mesh::answering::AvailabilitySource for NoBlock {
    async fn current_block(&self) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

#[tokio::test]
async fn the_sdk_sends_peer_requests_and_reads_their_replies() {
    let h = Harness::new(true).await;
    h.share().await;
    let pkg = Some("mesh-user");
    let card = json!({ "agent": "dproject", "capabilities": [{ "id": "dproject.schedule", "mode": "read", "model": false }, { "id": "dproject.merge", "mode": "action", "model": false }] });
    let frame = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.card", "id": "c1", "sender": MEMBER, "payload": card.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    assert_eq!(h.call(Method::GET, &format!("/api/sdk/v1/agent-mesh/peer-cards/{MEMBER}"), None, pkg).await.1["cards"]["dproject"][0]["id"], "dproject.schedule");
    assert!(h.call(Method::GET, "/api/sdk/v1/agent-mesh/cards", None, pkg).await.1["local"].as_array().unwrap().iter().any(|c| c["id"] == "core.presence"));
    assert_eq!(h.call(Method::GET, "/api/sdk/v1/agent-mesh/rosters", None, pkg).await.1["items"][0]["title"], "DLabsOS");

    let ask = json!({ "peer": MEMBER, "capability": "dproject.schedule", "project_ref": project().to_value(), "question": "when?", "args": {} });
    let asked = h.call(Method::POST, "/api/sdk/v1/agent-mesh/ask", Some(ask), pkg).await.1;
    assert_eq!(asked["status"], "pending");
    let corr = asked["corr_id"].as_str().unwrap().to_string();
    let reply = json!({ "corr_id": corr, "status": "answered", "text": "Friday" });
    let frame = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.answer", "id": "r1", "sender": MEMBER, "payload": reply.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let out = h.call(Method::GET, &format!("/api/sdk/v1/agent-mesh/outbound?corr_ids[]={corr}"), None, pkg).await.1;
    assert_eq!((out["items"][0]["status"].as_str(), out["items"][0]["result"]["text"].as_str()), (Some("answered"), Some("Friday")));

    let action = json!({ "peer": MEMBER, "capability": "dproject.merge", "project_ref": project().to_value(), "args": {}, "corr_id": "bad" });
    let (status, body) = h.call(Method::POST, "/api/sdk/v1/agent-mesh/action", Some(action), pkg).await;
    assert_eq!((status, body["key"].as_str()), (StatusCode::UNPROCESSABLE_ENTITY, Some("agent_mesh.invalid_request")));

    let open = json!({ "project_ref": project().to_value(), "participants": [format!("dproject@{MEMBER}")], "topic": "plan", "caps": { "max_turns": 2, "max_wall_s": 600 } });
    let thread = h.call(Method::POST, "/api/sdk/v1/agent-mesh/threads", Some(open), pkg).await.1;
    assert_eq!(thread["state"], "live");
    let turn = json!({ "peer": MEMBER, "capability": "dproject.schedule", "question": "and next?" });
    let path = format!("/api/sdk/v1/agent-mesh/threads/{}/ask", thread["thread_id"].as_str().unwrap());
    assert_eq!(h.call(Method::POST, &path, Some(turn), pkg).await.1["status"], "pending");
    let shown = h.call(Method::GET, &format!("/api/sdk/v1/agent-mesh/threads/{}", thread["id"]), None, pkg).await.1;
    assert_eq!(shown["turns"][0]["direction"], "out");
    assert_eq!(h.call(Method::POST, &format!("/api/sdk/v1/agent-mesh/threads/{}/stop", thread["id"]), None, pkg).await.1, json!({ "stopped": true }));

    let legacy = h.call(Method::POST, "/api/sdk/v1/agent-mesh/legacy-ask", Some(json!({ "endpoint_id": MEMBER, "question": "hi", "timeout_s": 1 })), pkg).await.1;
    assert_eq!(legacy, json!({ "answer": null }), "no reply within the timeout");
}

#[tokio::test]
async fn thread_ask_on_the_opener_node_is_answered_from_its_materials() {
    let h = Harness::new(true).await;
    h.share().await;
    let mesh = mesh_arc(&h);
    let resolver: dlabs_agent_mesh::answering::MaterialsResolver = Arc::new(|thread, question| {
        Box::pin(async move { Ok(json!({ "text": format!("{} -> {question}", thread.topic) }).as_object().cloned().unwrap()) })
    });
    mesh.register_materials("spec", resolver, false);
    let thread = mesh.thread_open(&project(), &json!([format!("dproject@{MEMBER}")]), "plan", &json!({ "max_turns": 5, "max_wall_s": 600 }), Some("spec:1")).await.unwrap();
    let ask = json!({ "corr_id": "corr-tread-1", "capability": "thread.ask", "project_ref": project().to_value(), "question": "what?", "thread_id": thread.thread_id, "turn": 1 });
    let frame = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.ask", "id": "t1", "sender": MEMBER, "payload": ask.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let answer = h.node.sent.lock().unwrap().iter().rev().find(|s| s.1 == "agent.answer").cloned().unwrap();
    assert_eq!((answer.2["status"].as_str(), answer.2["text"].as_str()), (Some("answered"), Some("plan -> what?")));
}

#[tokio::test]
async fn a_package_takes_tasks_of_its_kinds_and_finishes_its_async_actions_through_the_sdk() {
    let h = Harness::new(true).await;
    h.share().await;
    let package = Arc::new(FakePackage { calls: Mutex::new(Vec::new()) });
    let spec = json!({
        "agent": "dcode",
        "capabilities": [
            { "id": "dcode.audit_repo", "mode": "action", "model": false, "description": "audit" },
            { "id": "dcode.read", "mode": "read", "model": false, "description": "read", "presence": true },
        ],
        "task_kinds": ["code"],
    });
    dlabs_http::agent_mesh_runtime::register_package(&mesh_arc(&h), package.clone(), "mesh-user", &spec).unwrap();
    let pkg = Some("mesh-user");

    let assign = json!({ "task_ref": "t-c", "kind": "code", "title": "Login", "project_ref": project().to_value(), "assigned_by": MEMBER });
    let frame = json!({ "type": "mailbox", "app": "dtask", "msg_type": "task.assign", "id": "a1", "sender": MEMBER, "payload": assign.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let received = package.calls.lock().unwrap().iter().find(|(m, _)| m == "task:receive").cloned().unwrap();
    assert_eq!((received.1["task"]["title"].as_str(), &received.1["repo_path"]), (Some("Login"), &Value::Null));
    assert_eq!(h.tasks().await, 0, "a handled kind makes no core card");
    let task = h.get("/api/agent-mesh/tasks").await.1["items"][0].clone();
    assert_eq!((task["handler"].as_str(), task["local_ref"].as_str()), (Some("mesh-user"), Some("7")));

    let report = json!({ "local_ref": 7, "accept": true, "status": "in_progress" });
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/tasks/report", Some(report.clone()), pkg).await.1, json!({ "state": "accepted" }));
    let statuses: Vec<String> =
        h.node.sent.lock().unwrap().iter().filter(|s| s.1 == "task.status").map(|s| s.2["status"].as_str().unwrap().to_string()).collect();
    assert_eq!(statuses, vec!["todo", "in_progress"]);
    let other = Some("scoped");
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/tasks/report", Some(report), other).await.0, StatusCode::FORBIDDEN);

    let invoke = json!({ "capability": "dcode.audit_repo", "args": { "project_ref": project().to_value() } });
    let pending = h.call(Method::POST, "/api/sdk/v1/agent-mesh/invoke", Some(invoke), pkg).await.1;
    assert_eq!(pending["status"], "pending");
    let done = json!({ "caller": "owner", "corr_id": pending["corr_id"], "capability": "dcode.audit_repo", "result": { "status": "done", "result": { "summary": "ok" } } });
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/complete", Some(done.clone()), pkg).await.1, json!({ "completed": true }));
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/complete", Some(done), pkg).await.1, json!({ "completed": false }), "once");

    // a peer cannot name the repo a capability reads; a `presence` capability gets the owner's presence
    mesh_arc(&h).set_availability(Arc::new(NoBlock));
    let ask = json!({ "corr_id": "corr-read-1", "capability": "dcode.read", "project_ref": project().to_value(), "question": "?", "args": { "_repo_path": "/etc" } });
    let frame = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.ask", "id": "k1", "sender": MEMBER, "payload": ask.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame).await.unwrap();
    let read = package.calls.lock().unwrap().iter().find(|(m, _)| m == "dcode.read").cloned().unwrap();
    assert!(read.1["args"].get("_repo_path").is_none());
    assert!(read.1["presence"]["presence"].is_string() && read.1["presence"].get("manual").is_some(), "the owner's presence view");
}

#[tokio::test]
async fn a_legacy_query_is_gated_and_answered_through_the_sdk() {
    let h = Harness::new(true).await;
    h.share().await;
    let pkg = Some("mesh-user");
    let gate = |sender: &str| json!({ "sender": sender, "message_id": "q-1" });
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/legacy-gate", Some(gate(CONTACT)), pkg).await.1, json!({ "reason": "not_member" }));
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/legacy-gate", Some(gate(MEMBER)), pkg).await.1, json!({ "reason": null }));
    let audited = h.get("/api/agent-mesh/audit?kind=legacy_query").await.1;
    assert_eq!((audited["items"][0]["sender"].as_str(), audited["items"][0]["message_id"].as_str()), (Some(CONTACT), Some("dagent:q-1")));

    let reply = json!({ "endpoint_id": MEMBER, "in_reply_to": "q-2", "answer": "hello" });
    assert_eq!(h.call(Method::POST, "/api/sdk/v1/agent-mesh/legacy-reply", Some(reply), pkg).await.1, json!({ "sent": true }));
    let sent = h.node.sent.lock().unwrap().iter().rev().find(|s| s.1 == "reply").cloned().unwrap();
    assert_eq!((sent.0.as_str(), &sent.2), (MEMBER, &json!({ "in_reply_to": "q-2", "answer": "hello" })));
}

#[tokio::test]
async fn scoped_agent_mcp_serves_only_capability_tools_and_enforces_scope() {
    let h = Harness::new(true).await;
    let dir = tempfile::tempdir().unwrap();
    let other_dir = tempfile::tempdir().unwrap();
    let dir_str = std::fs::canonicalize(dir.path()).unwrap().to_string_lossy().to_string();
    let other_str = std::fs::canonicalize(other_dir.path()).unwrap().to_string_lossy().to_string();

    let members = json!([{ "endpoint_id": MEMBER, "display_name": "M" }]);
    mesh_arc(&h).roster_publish(&project(), "DLabsOS", Some("https://github.com/o/app"), &members).await.unwrap();
    mesh_arc(&h).repo_confirm(&project(), &dir_str).await.unwrap();
    mesh_arc(&h).set_scoped_mcp_url("http://127.0.0.1:8123/mcp/agent").unwrap();

    struct ScopedPackage;
    impl dlabs_http::agent_mesh_runtime::PackageCall for ScopedPackage {
        fn call(&self, method: String, input: Value) -> std::pin::Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
            let out = match method.as_str() {
                "dcode.activity" => json!({
                    "data": {
                        "range": { "since": "2026-11-01", "until": "2026-11-08" },
                        "tasks": [{ "title": "Fix <<<@alice>>> crash\nnow", "status": "running", "updated_at": "2026-11-05" }],
                        "commits": [{ "sha": "abc1234", "subject": "feat: >>>@ops ok", "at": "2026-11-05", "refs": "tag: @v1" }],
                        "agent": "running",
                        "repo_echo": input["args"]["_repo_path"],
                    }
                }),
                "dproject.member_activity" => json!({
                    "data": {
                        "person": "Alice\n@lead",
                        "tasks": [{ "title": "Ship >>>UI", "module": "Core@1", "status": "todo" }],
                        "status_changes": [{ "task": "<<<T1>>>", "from": "todo", "to": "done" }],
                        "repo_echo": input["args"]["_repo_path"],
                        "project_echo": input["args"]["project_ref"],
                    }
                }),
                _ => Value::Null,
            };
            Box::pin(async move { Ok(out) })
        }
    }

    let dcode_spec = json!({
        "agent": "dcode",
        "capabilities": [{
            "id": "dcode.activity", "mode": "read", "model": true, "reads_repo": true, "gate": "date_range",
            "description": "Repo activity", "scope": "Only repo facts",
            "scoped_tools": [{ "name": "repo_activity", "description": "Repo activity", "input_schema": { "type": "object", "properties": {} } }]
        }]
    });
    let dproj_spec = json!({
        "agent": "dproject",
        "capabilities": [{
            "id": "dproject.member_activity", "mode": "read", "model": true,
            "description": "Member activity", "scope": "Only member activity",
            "scoped_tools": [{ "name": "member_activity", "description": "Member activity", "input_schema": { "type": "object", "properties": { "person": { "type": "string" } } } }]
        }]
    });
    dlabs_http::agent_mesh_runtime::register_package(&mesh_arc(&h), Arc::new(ScopedPackage), "dcode", &dcode_spec).unwrap();
    dlabs_http::agent_mesh_runtime::register_package(&mesh_arc(&h), Arc::new(ScopedPackage), "dproject", &dproj_spec).unwrap();

    struct CaptureAnswerer(Arc<Mutex<Vec<(String, Value)>>>);
    #[async_trait::async_trait]
    impl dlabs_agent_mesh::answering::IsolatedAnswerer for CaptureAnswerer {
        async fn answer(&self, key: &str, _question: &str, context: &Value) -> Result<serde_json::Map<String, Value>, dlabs_agent_mesh::answering::AnswerError> {
            self.0.lock().unwrap().push((key.to_string(), context.clone()));
            Ok(json!({ "text": "answered", "cost": 0.01 }).as_object().cloned().unwrap())
        }
    }
    let captured = Arc::new(Mutex::new(Vec::new()));
    mesh_arc(&h).set_answerer(Arc::new(CaptureAnswerer(captured.clone())));

    let ask_code = json!({ "corr_id": "corr-scoped-1", "capability": "dcode.activity", "project_ref": project().to_value(), "question": "what changed?" });
    let frame_code = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.ask", "id": "sc1", "sender": MEMBER, "payload": ask_code.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame_code).await.unwrap();

    let ask_member = json!({ "corr_id": "corr-scoped-2", "capability": "dproject.member_activity", "project_ref": project().to_value(), "question": "how is Alice?" });
    let frame_member = json!({ "type": "mailbox", "app": "dagent", "msg_type": "agent.ask", "id": "sc2", "sender": MEMBER, "payload": ask_member.to_string() });
    dlabs_http::agent_mesh::handle_inbound(&h.state, &frame_member).await.unwrap();

    let calls = captured.lock().unwrap().clone();
    assert_eq!(calls.len(), 2);
    let code_token = calls[0].1["mcp"]["token"].as_str().unwrap().to_string();
    let member_token = calls[1].1["mcp"]["token"].as_str().unwrap().to_string();
    assert!(calls[0].1["mcp"]["url"].as_str().unwrap().ends_with("/mcp/agent"));

    let mcp_call = |token: Option<&str>, method: &str, params: Value| {
        let app = h.app.clone();
        let token = token.map(str::to_string);
        let method = method.to_string();
        async move {
            let mut req = Request::builder().method(Method::POST).uri("/mcp/agent").header("content-type", "application/json");
            if let Some(t) = token {
                req = req.header("authorization", format!("Bearer {t}"));
            }
            let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
            let res = app.oneshot(req.body(Body::from(body)).unwrap()).await.unwrap();
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };

    assert_eq!(mcp_call(None, "tools/list", json!({})).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(mcp_call(Some("wrong"), "tools/list", json!({})).await.0, StatusCode::UNAUTHORIZED);

    let (st, list_code) = mcp_call(Some(&code_token), "tools/list", json!({})).await;
    assert_eq!(st, StatusCode::OK);
    let tool_names: Vec<&str> = list_code["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(tool_names, vec!["repo_activity"]);

    // Token enforces bound _repo_path (even if caller passes a bogus path) and sanitizes peer text.
    let (_, call_code) = mcp_call(
        Some(&code_token),
        "tools/call",
        json!({ "name": "repo_activity", "arguments": { "_repo_path": "/etc", "since": "2026-11-01", "until": "2026-11-07" } }),
    )
    .await;
    let code_json: Value = serde_json::from_str(call_code["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(code_json["repo_echo"], dir_str);
    assert_eq!(code_json["tasks"][0]["title"], "Fix ＠alice crash now");
    assert_eq!(code_json["commits"][0]["subject"], "feat: ＠ops ok");

    // Bad range on scoped tool fails with isError: true.
    let (_, bad_range) = mcp_call(
        Some(&code_token),
        "tools/call",
        json!({ "name": "repo_activity", "arguments": { "since": "2026-11-10", "until": "2026-11-01" } }),
    )
    .await;
    assert_eq!(bad_range["result"]["isError"], true);

    // member_activity works with its own token and refuses missing person.
    let (_, call_member) = mcp_call(
        Some(&member_token),
        "tools/call",
        json!({ "name": "member_activity", "arguments": { "person": "Alice", "project_ref": { "uid": "evil" }, "_repo_path": "/etc" } }),
    )
    .await;
    let member_json: Value = serde_json::from_str(call_member["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(member_json["repo_echo"], json!(dir_str), "the token's repo binding wins over a model-supplied path");
    assert_eq!(member_json["project_echo"], project().to_value());
    assert_eq!(member_json["person"], "Alice ＠lead");
    assert_eq!(member_json["tasks"][0]["title"], "Ship UI");
    assert_eq!(member_json["status_changes"][0]["task"], "T1");

    // Rebinding the repo invalidates the previously bound repo token on repo_activity call.
    mesh_arc(&h).repo_confirm(&project(), &other_str).await.unwrap();
    let (_, after_rebind) = mcp_call(
        Some(&code_token),
        "tools/call",
        json!({ "name": "repo_activity", "arguments": {} }),
    )
    .await;
    assert_eq!(after_rebind["result"]["isError"], true);

    // Turning a capability owner_only hides its tools from tools/list immediately.
    let owner_only_card = dlabs_agent_mesh::AgentCard::new(
        "dproject",
        "DProject",
        vec![
            dlabs_agent_mesh::Capability::new("dproject.member_activity", dlabs_agent_mesh::Mode::Read, true, "m", Arc::new(|_| Box::pin(async { Ok(dlabs_agent_mesh::HandlerOutput::Text("ok".into())) })))
                .unwrap()
                .owner_only(true),
        ],
    );
    mesh_arc(&h).registry.register(owner_only_card).unwrap();
    assert_eq!(mcp_call(Some(&member_token), "tools/list", json!({})).await.1["result"]["tools"], json!([]));

    // Denying contact stops token resolution (401).
    mesh_arc(&h).deny_contact(MEMBER).await.unwrap();
    assert_eq!(mcp_call(Some(&code_token), "tools/list", json!({})).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn dcalendar_proposals_honor_sharing_roster_preferences_reject_and_sweep() {
    use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager, PluginHostServices, permissions::PackagePermissions};

    const DCAL_WASM: &[u8] = include_bytes!("../../../plugins/DCalendar/server/backend.wasm");

    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("plugins/DCalendar")).unwrap();
    std::fs::write(root.path().join("plugins/DCalendar/manifest.json"), include_str!("../../../plugins/DCalendar/manifest.json")).unwrap();

    let pool = dlabs_db::DbPool::connect(root.path().join("core.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    let mut config = dlabs_config::Config::for_data_dir(root.path().to_path_buf());
    config.workspace_root = root.path().to_path_buf();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let core_port = listener.local_addr().unwrap().port();

    let services = PluginHostServices {
        base_packages_dir: root.path().join("packages"),
        ..Default::default()
    };
    services.settings.write().await.insert("kernel.ports".to_string(), json!({ "core": core_port }).to_string());

    let engine = Arc::new(HostEngine::new().unwrap());
    let cache = Arc::new(CompileCache::new(root.path().join("cache")));
    let plugin_manager = Arc::new(PluginHostManager::with_services(engine, cache, Arc::new(services)));

    let mut perms = PackagePermissions { db: true, kv: true, core: true, ..Default::default() };
    perms.settings.insert("*".to_string());
    perms.http.insert("127.0.0.1".to_string());
    perms.http.insert("localhost".to_string());
    plugin_manager
        .load_package_with_options("dcalendar", "1.0.0", DCAL_WASM, Some(PackageLimits::default()), Some(perms), None)
        .await
        .unwrap();

    let dcal_pkg = plugin_manager.get_package("dcalendar").await.unwrap();
    let dcal_pool = dcal_pkg.db_pool.clone().unwrap();
    for stmt in include_str!("../../../plugins/DCalendar/server/migrations/0001_baseline.sql").split(';') {
        let trimmed = stmt.trim();
        if !trimmed.is_empty() {
            sqlx::query(trimmed).execute(&dcal_pool).await.unwrap();
        }
    }

    let mailbox = Arc::new(FakeMailbox::default());
    let node = Arc::new(FakeNode::default());
    let state = AppState::new()
        .with_config(Arc::new(config))
        .with_db_pool(pool)
        .with_handover_mailbox(mailbox)
        .with_plugin_manager(plugin_manager.clone());
    state.p2p_service().add_contact(MEMBER.to_string(), true, None);
    let state = dlabs_http::agent_mesh::attach(state, node.clone(), MeshConfig { enabled: true, async_max_minutes: 10080 }).await;
    plugin_manager
        .services()
        .set_core_provider(Arc::new(dlabs_http::core_provider::HostCore::new(state.clone())))
        .await;
    let mesh = state.agent_mesh.clone().unwrap();
    mesh.roster_publish(
        &project(),
        "DLabsOS",
        None,
        &json!([{ "endpoint_id": SELF, "display_name": "Self" }, { "endpoint_id": MEMBER, "display_name": "M" }]),
    )
    .await
    .unwrap();

    let app = create_app(state);
    let server_app = app.clone();
    let _server_task = tokio::spawn(async move {
        let _ = axum::serve(listener, server_app).await;
    });

    // Set owner timezone and timed reminders in DCalendar preferences.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/plugins/dcalendar/preferences")
                .header("content-type", "application/json")
                .header("x-dlabsos-request", "1")
                .body(Body::from(json!({ "timezone": "Asia/Jakarta", "reminders": { "timed": [5, 30], "all_day": [-540] } }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let now = chrono::Utc::now();
    let slot_start = (now + chrono::Duration::hours(24)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let slot_end = (now + chrono::Duration::hours(24) + chrono::Duration::minutes(30)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    let insert_pending = |corr_id: &str, shared_proj: Value, created_at: chrono::DateTime<chrono::Utc>| {
        let dcal_pool = dcal_pool.clone();
        let mesh = mesh.clone();
        let slot_start = slot_start.clone();
        let slot_end = slot_end.clone();
        let corr_id = corr_id.to_string();
        async move {
            sqlx::query(
                "INSERT INTO agent_inbound (sender, corr_id, kind, capability, project_key, project_ref, args, args_hash, state, deadline_at, created_at, updated_at)
                 VALUES (?, ?, 'action', 'dcalendar.propose_slot', 'k', ?, '{}', 'hash', 'running_async', ?, ?, ?)",
            )
            .bind(MEMBER)
            .bind(&corr_id)
            .bind(shared_proj.to_string())
            .bind((now + chrono::Duration::days(7)).format("%Y-%m-%d %H:%M:%S").to_string())
            .bind(created_at.format("%Y-%m-%d %H:%M:%S").to_string())
            .bind(created_at.format("%Y-%m-%d %H:%M:%S").to_string())
            .execute(mesh.pool().inner())
            .await
            .unwrap();

            let cands = json!([{ "start": slot_start, "end": slot_end }]).to_string();
            let created_iso = created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            sqlx::query(
                "INSERT INTO dcalendar_proposals (corr_id, sender, project_provider, project_uid, project_creator, title, duration_minutes, candidates, status, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, 30, ?, 'pending', ?, ?)",
            )
            .bind(&corr_id)
            .bind(MEMBER)
            .bind(shared_proj["provider"].as_str().unwrap())
            .bind(shared_proj["uid"].as_str().unwrap())
            .bind(shared_proj["creator"].as_str().unwrap())
            .bind(format!("Sync {corr_id}"))
            .bind(cands)
            .bind(&created_iso)
            .bind(&created_iso)
            .execute(&dcal_pool)
            .await
            .unwrap();
        }
    };

    // 1. Shared project sets can_share = true; unshared project sets can_share = false.
    insert_pending("corr-shared", project().to_value(), now).await;
    let private_proj = ProjectRef::new("dproject", "unshared-uid", SELF).unwrap();
    insert_pending("corr-priv", private_proj.to_value(), now).await;

    let res = app
        .clone()
        .oneshot(Request::builder().method(Method::GET).uri("/api/plugins/dcalendar/proposals").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let list: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let props = list["proposals"].as_array().unwrap();
    assert_eq!(props.len(), 2);
    let shared_p = props.iter().find(|p| p["corr_id"] == "corr-shared").unwrap();
    let priv_p = props.iter().find(|p| p["corr_id"] == "corr-priv").unwrap();
    assert_eq!(shared_p["can_share"], true);
    assert_eq!(priv_p["can_share"], false);

    // 2. Accept shared proposal: creates shared event in Asia/Jakarta with reminders [5, 30].
    let shared_id = shared_p["id"].as_i64().unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/plugins/dcalendar/proposals/{shared_id}/accept"))
                .header("content-type", "application/json")
                .header("x-dlabsos-request", "1")
                .body(Body::from(json!({ "index": 0, "share": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let acc_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let ev_id = acc_val["event"]["id"].as_i64().unwrap();

    let (ev_tz, ev_vis): (String, String) = sqlx::query_as("SELECT tzid, visibility FROM dcalendar_events WHERE id = ?")
        .bind(ev_id)
        .fetch_one(&dcal_pool)
        .await
        .unwrap();
    assert_eq!(ev_tz, "Asia/Jakarta");
    assert_eq!(ev_vis, "shared");
    let rems: Vec<i64> = sqlx::query_scalar("SELECT offset_minutes FROM dcalendar_reminders WHERE event_id = ? ORDER BY offset_minutes")
        .bind(ev_id)
        .fetch_all(&dcal_pool)
        .await
        .unwrap();
    assert_eq!(rems, vec![5, 30]);

    // 3. Reject when core already ended inbound state -> 422 (NOT 200 ok) and status='expired'.
    let priv_id = priv_p["id"].as_i64().unwrap();
    sqlx::query("UPDATE agent_inbound SET state = 'failed' WHERE sender = ? AND corr_id = 'corr-priv'")
        .bind(MEMBER)
        .execute(mesh.pool().inner())
        .await
        .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/plugins/dcalendar/proposals/{priv_id}/reject"))
                .header("content-type", "application/json")
                .header("x-dlabsos-request", "1")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let st: String = sqlx::query_scalar("SELECT status FROM dcalendar_proposals WHERE id = ?")
        .bind(priv_id)
        .fetch_one(&dcal_pool)
        .await
        .unwrap();
    assert_eq!(st, "expired");

    // 4. Sweep expires proposals >1 minute old when core says not live, keeping brand-new ones.
    insert_pending("corr-stale", project().to_value(), now - chrono::Duration::minutes(3)).await;
    sqlx::query("UPDATE agent_inbound SET state = 'failed' WHERE sender = ? AND corr_id = 'corr-stale'")
        .bind(MEMBER)
        .execute(mesh.pool().inner())
        .await
        .unwrap();
    insert_pending("corr-live", project().to_value(), now - chrono::Duration::minutes(3)).await;

    let res = app
        .clone()
        .oneshot(Request::builder().method(Method::GET).uri("/api/plugins/dcalendar/proposals").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let swept: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let swept_ids: Vec<&str> = swept["proposals"].as_array().unwrap().iter().filter_map(|p| p["corr_id"].as_str()).collect();
    assert_eq!(swept_ids, vec!["corr-live"]);

    // 5. Removing MEMBER from roster causes accept on corr-live to fail 422 proposal_sender_left,
    // reject proposal without creating an event, and deliver rejected/not_member.
    let live_id = swept["proposals"][0]["id"].as_i64().unwrap();
    mesh.roster_publish(&project(), "DLabsOS", None, &json!([{ "endpoint_id": SELF, "display_name": "Self" }]))
        .await
        .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/plugins/dcalendar/proposals/{live_id}/accept"))
                .header("content-type", "application/json")
                .header("x-dlabsos-request", "1")
                .body(Body::from(json!({ "index": 0 }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let err_val: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(err_val["key"], "dcalendar::errors.proposal_sender_left");
    let st: String = sqlx::query_scalar("SELECT status FROM dcalendar_proposals WHERE id = ?")
        .bind(live_id)
        .fetch_one(&dcal_pool)
        .await
        .unwrap();
    assert_eq!(st, "rejected");
    let ev_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dcalendar_events")
        .fetch_one(&dcal_pool)
        .await
        .unwrap();
    assert_eq!(ev_count, 1);
    {
        let sent = node.sent.lock().unwrap();
        assert!(sent.iter().any(|(to, kind, body)| to == MEMBER && kind == "agent.action_result" && body["reason"] == "not_member"));
    }

    // 6. U3.4: `dcalendar.propose_slot` extension sanitizes title, stores UTC 'Z' slots, puts refusals in `result.summary`, and surfaces DB errors.
    let s1 = (now + chrono::Duration::hours(48)).format("%Y-%m-%dT%H:%M:%S+00:00").to_string();
    let e1 = (now + chrono::Duration::hours(48) + chrono::Duration::minutes(30))
        .format("%Y-%m-%dT%H:%M:%S+00:00")
        .to_string();
    let ok_raw = plugin_manager
        .dispatch_extension(
            "dcalendar",
            "agent-mesh",
            "dcalendar.propose_slot",
            &json!({
                "corr_id": "corr-ext-ok",
                "caller": { "is_owner": false, "peer": MEMBER, "project_ref": project().to_value() },
                "args": {
                    "title": "  Planning\x07\nMeeting\x1f ",
                    "duration_minutes": 30,
                    "candidates": [{ "start": s1, "end": e1 }]
                }
            })
            .to_string(),
        )
        .await
        .unwrap();
    let ok_json: Value = serde_json::from_str(&ok_raw).unwrap();
    assert_eq!(ok_json["status"], "pending");
    let (saved_title, saved_cands): (String, String) =
        sqlx::query_as("SELECT title, candidates FROM dcalendar_proposals WHERE corr_id = 'corr-ext-ok'")
            .fetch_one(&dcal_pool)
            .await
            .unwrap();
    assert_eq!(saved_title, "Planning Meeting");
    let parsed_cands: Value = serde_json::from_str(&saved_cands).unwrap();
    let stored_start = parsed_cands[0]["start"].as_str().unwrap();
    assert!(stored_start.ends_with('Z') && !stored_start.contains("+00:00"), "expected Z format, got {stored_start}");

    let bad_raw = plugin_manager
        .dispatch_extension(
            "dcalendar",
            "agent-mesh",
            "dcalendar.propose_slot",
            &json!({
                "corr_id": "corr-ext-bad",
                "caller": { "is_owner": false, "peer": MEMBER, "project_ref": project().to_value() },
                "args": { "title": "Bad", "duration_minutes": 1, "candidates": [] }
            })
            .to_string(),
        )
        .await
        .unwrap();
    let bad_json: Value = serde_json::from_str(&bad_raw).unwrap();
    assert_eq!(bad_json["status"], "failed");
    assert!(bad_json["result"]["summary"].as_str().is_some_and(|s| s.contains("duration_minutes")));

    sqlx::query("ALTER TABLE dcalendar_proposals RENAME TO dcalendar_proposals_bak")
        .execute(&dcal_pool)
        .await
        .unwrap();
    let db_err = plugin_manager
        .dispatch_extension(
            "dcalendar",
            "agent-mesh",
            "dcalendar.propose_slot",
            &json!({
                "corr_id": "corr-ext-dberr",
                "caller": { "is_owner": false, "peer": MEMBER, "project_ref": project().to_value() },
                "args": {
                    "title": "Should Fail",
                    "duration_minutes": 30,
                    "candidates": [{ "start": s1, "end": e1 }]
                }
            })
            .to_string(),
        )
        .await;
    sqlx::query("ALTER TABLE dcalendar_proposals_bak RENAME TO dcalendar_proposals")
        .execute(&dcal_pool)
        .await
        .unwrap();
    assert!(db_err.is_err(), "DB insert failure must error instead of returning pending");
}
