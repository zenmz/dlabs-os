#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_agent_mesh::registry::CapabilityHandler;
use dlabs_agent_mesh::{
    AgentCard, AgentMesh, AuditEntry, Caller, Capability, HandlerOutput, MeshConfig, MeshNode, Mode, PolicyRequest, ProjectRef,
    RefusalReason,
};
use dlabs_db::DbPool;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

const SELF: &str = "a4000000000000000000000000000000000000000000000000000000000000a4";
const MEMBER: &str = "b4000000000000000000000000000000000000000000000000000000000000b4";
const CONTACT: &str = "c4000000000000000000000000000000000000000000000000000000000000c4";
const OTHER: &str = "d4000000000000000000000000000000000000000000000000000000000000d4";

type Sent = (String, String, String, Value);

struct FakeNode {
    sent: Mutex<Vec<Sent>>,
    ids: Mutex<Vec<String>>,
    contacts: Mutex<Vec<String>>,
}

#[async_trait::async_trait]
impl MeshNode for FakeNode {
    fn endpoint_id(&self) -> String {
        SELF.to_string()
    }

    async fn send(&self, to: &str, app: &str, msg_type: &str, id: &str, payload: &Value) -> Result<(), String> {
        self.ids.lock().unwrap().push(id.to_string());
        self.sent.lock().unwrap().push((to.to_string(), app.to_string(), msg_type.to_string(), payload.clone()));
        Ok(())
    }

    async fn contacts(&self) -> Result<Vec<String>, String> {
        Ok(self.contacts.lock().unwrap().clone())
    }

    async fn broadcast(&self, _channel: &str, _event: &str, _data: &Value) {}
}

struct Harness {
    mesh: Arc<AgentMesh>,
    node: Arc<FakeNode>,
    _tmp: tempfile::TempDir,
}

impl Harness {
    async fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let pool = DbPool::connect(tmp.path().join("core.sqlite")).await.unwrap();
        dlabs_db::migrate(&pool).await.unwrap();
        let node = Arc::new(FakeNode { sent: Mutex::new(Vec::new()), ids: Mutex::new(Vec::new()), contacts: Mutex::new(vec![MEMBER.into(), CONTACT.into()]) });
        let config = MeshConfig { enabled: true, async_max_minutes: 240 };
        let mesh = AgentMesh::boot(pool, node.clone(), config).await.unwrap();
        Self { mesh, node, _tmp: tmp }
    }

    fn project() -> ProjectRef {
        ProjectRef::new("tracker", "p", SELF).unwrap()
    }

    /// A roster this node created, with MEMBER in it.
    async fn share(&self) {
        let members = json!([{ "endpoint_id": SELF }, { "endpoint_id": MEMBER, "display_name": "M" }]);
        self.mesh.roster_publish(&Self::project(), "P", None, &members).await.unwrap();
        self.node.sent.lock().unwrap().clear();
    }

    async fn frame(&self, app: &str, msg_type: &str, sender: &str, payload: Value, id: &str) {
        let frame = json!({ "type": "mailbox", "app": app, "msg_type": msg_type, "id": id, "sender": sender, "payload": payload.to_string() });
        self.mesh.handle_frame(&frame).await.unwrap();
    }

    fn sent(&self) -> Vec<Sent> {
        self.node.sent.lock().unwrap().clone()
    }

    fn last_sent(&self, msg_type: &str) -> Value {
        self.sent().into_iter().rev().find(|s| s.2 == msg_type).map(|s| s.3).unwrap_or(Value::Null)
    }

    async fn scalar(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(self.mesh.pool().inner()).await.unwrap()
    }

    async fn audit(&self, filter: &[(&str, &str)]) -> Vec<Value> {
        let filters = filter.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
        self.mesh.audit_recent(&filters, 500).await.unwrap()
    }

    fn ask(corr: &str, capability: &str) -> Value {
        json!({ "corr_id": corr, "capability": capability, "project_ref": Self::project().to_value(), "question": "how is it going?" })
    }
}

fn handler(fields: Value) -> CapabilityHandler {
    Arc::new(move |_call| {
        let fields = fields.clone();
        Box::pin(async move { Ok(HandlerOutput::Fields(fields.as_object().cloned().unwrap_or_default())) })
    })
}

fn counting_action(runs: Arc<Mutex<u32>>) -> Capability {
    let handler: CapabilityHandler = Arc::new(move |_call| {
        let runs = runs.clone();
        Box::pin(async move {
            *runs.lock().unwrap() += 1;
            Ok(HandlerOutput::Fields(json!({ "summary": "pushed" }).as_object().cloned().unwrap_or_default()))
        })
    });
    Capability::new("tracker.push", Mode::Action, false, "push", handler).unwrap()
}

// ---- project ref & roster ----

#[test]
fn project_key_is_sha256_of_the_unescaped_json_triple() {
    let project = ProjectRef::new("track/er", "ü", SELF).unwrap();
    let expected = hex::encode(Sha256::digest(format!("[\"track/er\",\"ü\",\"{SELF}\"]").as_bytes()));
    assert_eq!(project.key(), expected);
    assert!(ProjectRef::new("a\u{1}", "p", SELF).is_none());
    assert!(ProjectRef::new("a", "p", "nope").is_none());
}

#[tokio::test]
async fn a_roster_from_its_creator_is_stored_once_and_stale_or_foreign_ones_are_dropped() {
    let h = Harness::new().await;
    let project = ProjectRef::new("tracker", "q", MEMBER).unwrap();
    let roster = |version: i64| json!({ "project_ref": project.to_value(), "version": version, "title": "Q", "members": [{ "endpoint_id": SELF }] });

    h.frame("droster", "roster", CONTACT, roster(1), "r-0").await;
    assert!(!h.mesh.is_member(SELF, &project).await.unwrap(), "only the creator may publish");
    h.frame("droster", "roster", MEMBER, roster(2), "r-1").await;
    assert!(h.mesh.is_member(SELF, &project).await.unwrap());
    assert_eq!(h.mesh.roster_receive(MEMBER, &roster(2)).await.unwrap(), "stale");
    assert_eq!(h.mesh.roster_receive(MEMBER, &json!({ "project_ref": { "provider": 1 } })).await.unwrap(), "malformed");
    assert_eq!(h.mesh.shared_projects(MEMBER).await.unwrap(), vec![project]);

    let dropped = h.audit(&[("decision", "dropped")]).await;
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0]["summary"], "not_creator");
    assert_eq!(dropped[0]["message_id"], "droster:r-0");
}

#[tokio::test]
async fn publishing_sends_the_new_version_to_members_and_removed_endpoints() {
    let h = Harness::new().await;
    assert!(h.mesh.roster_publish(&ProjectRef::new("tracker", "x", MEMBER).unwrap(), "X", None, &json!([])).await.is_err());

    h.share().await;
    let published = h.mesh.roster_publish(&Harness::project(), "P", Some("git@github.com:o/r.git"), &json!([{ "endpoint_id": CONTACT }])).await.unwrap();
    assert_eq!(published.version, 2);
    let mut to: Vec<String> = h.sent().into_iter().filter(|s| s.1 == "droster").map(|s| s.0).collect();
    to.sort();
    assert_eq!(to, vec![MEMBER.to_string(), CONTACT.to_string()], "the removed member learns it is out");
    assert!(!h.mesh.is_member(MEMBER, &Harness::project()).await.unwrap());
    assert_eq!(h.mesh.repo_of(&Harness::project()).await.unwrap().as_deref(), Some("git@github.com:o/r.git"));
}

// ---- policy ----

#[tokio::test]
async fn the_legacy_gate_needs_a_shared_project_only_while_the_mesh_is_on() {
    let h = Harness::new().await;
    h.share().await;
    assert_eq!(h.mesh.decide_legacy(CONTACT), Some(RefusalReason::NotMember));
    assert_eq!(h.mesh.decide_legacy(MEMBER), None);

    h.mesh.deny_contact(MEMBER).await.unwrap();
    assert_eq!(h.mesh.decide_legacy(MEMBER), Some(RefusalReason::Blocked));
    h.mesh.clear_contact(MEMBER).await.unwrap();

    h.mesh.set_enabled(false);
    assert_eq!(h.mesh.decide_legacy(CONTACT), None, "off: as before the mesh existed");
}

#[tokio::test]
async fn the_handover_gate_refuses_a_stranger_and_audits_it() {
    let h = Harness::new().await;
    h.share().await;
    let gate = h.mesh.handover_gate();
    assert_eq!(gate(CONTACT).as_deref(), Some("not_member"));
    assert_eq!(gate(MEMBER), None);
    for _ in 0..50 {
        if !h.audit(&[("sender", CONTACT)]).await.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let rows = h.audit(&[("sender", CONTACT)]).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["kind"], "legacy_handover");
    assert_eq!(rows[0]["decision"], "rejected");
    assert_eq!(rows[0]["reason"], "not_member");
}

#[tokio::test]
async fn preflight_rate_limits_six_requests_a_minute_and_then_blocks_denied_contacts() {
    let h = Harness::new().await;
    for _ in 0..6 {
        assert_eq!(h.mesh.preflight(MEMBER), None);
    }
    assert_eq!(h.mesh.preflight(MEMBER), Some(RefusalReason::Rate));
    h.mesh.deny_contact(CONTACT).await.unwrap();
    assert_eq!(h.mesh.preflight(CONTACT), Some(RefusalReason::Blocked));
}

#[tokio::test]
async fn decisions_follow_roster_registry_private_focus_and_gates() {
    let h = Harness::new().await;
    h.share().await;
    let read = Capability::new("tracker.status", Mode::Read, false, "status", handler(json!({ "text": "ok" }))).unwrap();
    let runs = Arc::new(Mutex::new(0));
    h.mesh.registry.register(AgentCard::new("tracker", "Tracker", vec![read, counting_action(runs)])).unwrap();
    let ask = |sender: &str, cap: &str| PolicyRequest::new(sender, "ask", Harness::project(), cap);

    assert_eq!(h.mesh.decide(&ask(CONTACT, "tracker.status")).await.unwrap().reason, Some(RefusalReason::NotMember));
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.status")).await.unwrap().outcome, "allow");
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.nope")).await.unwrap().outcome, "unavailable");
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.push")).await.unwrap().outcome, "unavailable", "mode must match");
    let action = PolicyRequest::new(MEMBER, "action", Harness::project(), "tracker.push");
    assert_eq!(h.mesh.decide(&action).await.unwrap().outcome, "queue");

    h.mesh.set_private(&Harness::project(), true).await.unwrap();
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.status")).await.unwrap().reason, Some(RefusalReason::Private));
    assert_eq!(h.mesh.decide(&ask(MEMBER, "core.presence")).await.unwrap().outcome, "allow", "presence stays readable");
    h.mesh.set_private(&Harness::project(), false).await.unwrap();

    h.mesh.presence_set_manual("focus", None).await.unwrap();
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.status")).await.unwrap().reason, Some(RefusalReason::Focus));
    assert_eq!(h.mesh.decide(&action).await.unwrap().outcome, "queue", "focus still queues actions");
    h.mesh.presence_clear_manual().await.unwrap();

    h.mesh.gates.gate("tracker.status", Arc::new(|_| false));
    assert_eq!(h.mesh.decide(&ask(MEMBER, "tracker.status")).await.unwrap().reason, Some(RefusalReason::PackageGate));
}

#[tokio::test]
async fn a_repo_scoped_read_waits_for_the_owner_to_confirm_the_binding() {
    let h = Harness::new().await;
    h.mesh.roster_publish(&Harness::project(), "P", Some("https://github.com/o/r"), &json!([{ "endpoint_id": MEMBER }])).await.unwrap();
    h.mesh.registry.register(AgentCard::new("code", "Code", vec![Capability::new("code.read", Mode::Read, false, "r", handler(json!({}))).unwrap()])).unwrap();
    h.mesh.gates.reads_repo("code.read");
    let ask = PolicyRequest::new(MEMBER, "ask", Harness::project(), "code.read");
    assert_eq!(h.mesh.decide(&ask).await.unwrap().reason, Some(RefusalReason::RepoUnlinked));

    let dir = tempfile::tempdir().unwrap();
    h.mesh.repo_confirm(&Harness::project(), dir.path().to_str().unwrap()).await.unwrap();
    let decision = h.mesh.decide(&ask).await.unwrap();
    assert_eq!(decision.outcome, "allow");
    assert!(decision.repo_path.is_some());

    h.mesh.roster_publish(&Harness::project(), "P", Some("https://github.com/o/other"), &json!([{ "endpoint_id": MEMBER }])).await.unwrap();
    assert_eq!(h.mesh.decide(&ask).await.unwrap().reason, Some(RefusalReason::RepoUnlinked), "a new repo hint unlinks");
    assert_eq!(dlabs_agent_mesh::policy::normalize_remote("git@GitHub.com:o/r.git"), dlabs_agent_mesh::policy::normalize_remote("https://github.com/o/r/"));
}

// ---- inbound requests and approvals ----

#[tokio::test]
async fn a_member_read_is_answered_and_a_stranger_is_denied_not_member() {
    let h = Harness::new().await;
    h.share().await;
    h.mesh.registry.register(AgentCard::new("tracker", "T", vec![Capability::new("tracker.status", Mode::Read, false, "s", handler(json!({ "text": "on track", "data": { "progress": 40 } }))).unwrap()])).unwrap();

    h.frame("dagent", "agent.ask", MEMBER, Harness::ask("corr-0001", "tracker.status"), "m1").await;
    let answer = h.last_sent("agent.answer");
    assert_eq!(answer["status"], "answered");
    assert_eq!(answer["text"], "on track");
    assert_eq!(answer["data"]["progress"], 40, "model-free capabilities send data");

    h.frame("dagent", "agent.ask", CONTACT, Harness::ask("corr-0002", "tracker.status"), "m2").await;
    let denied = h.last_sent("agent.answer");
    assert_eq!(denied["status"], "denied");
    assert_eq!(denied["reason"], "not_member");

    h.frame("dagent", "agent.ask", OTHER, Harness::ask("corr-0003", "tracker.status"), "m3").await;
    assert_eq!(h.sent().iter().filter(|s| s.2 == "agent.answer").count(), 2, "an unknown sender gets no reply");
    assert_eq!(h.audit(&[("sender", OTHER)]).await[0]["summary"], "unknown_sender");

    h.frame("dagent", "agent.ask", MEMBER, json!({ "corr_id": "x" }), "m4").await;
    assert_eq!(h.audit(&[("decision", "dropped")]).await[0]["summary"], "malformed");
}

#[tokio::test]
async fn core_presence_is_answered_through_the_core_card() {
    let h = Harness::new().await;
    h.share().await;
    h.frame("dagent", "agent.ask", MEMBER, Harness::ask("corr-pres1", "core.presence"), "p1").await;
    let answer = h.last_sent("agent.answer");
    assert_eq!(answer["status"], "answered");
    assert_eq!(answer["data"]["presence"], "away", "no desktop activity reported");
}

#[tokio::test]
async fn an_action_waits_for_the_owner_runs_once_when_approved_and_never_when_rejected() {
    let h = Harness::new().await;
    h.share().await;
    let runs = Arc::new(Mutex::new(0));
    h.mesh.registry.register(AgentCard::new("tracker", "T", vec![counting_action(runs.clone())])).unwrap();
    let request = |corr: &str| json!({ "corr_id": corr, "capability": "tracker.push", "project_ref": Harness::project().to_value(), "args": { "b": 1, "a": 2 } });

    h.frame("dagent", "agent.action_request", MEMBER, request("act-00001"), "a1").await;
    assert_eq!(h.last_sent("agent.answer")["status"], "pending_approval");
    assert_eq!(*runs.lock().unwrap(), 0);
    let queue = h.mesh.queue_pending().await.unwrap();
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0]["sender"], MEMBER);

    h.frame("dagent", "agent.action_request", MEMBER, request("act-00001"), "a1-again").await;
    assert_eq!(h.mesh.queue_pending().await.unwrap().len(), 1, "a redelivered request is queued once");

    let approved = h.mesh.approve(MEMBER, "act-00001").await.unwrap();
    assert_eq!(approved.status, "done");
    assert_eq!(h.mesh.approve(MEMBER, "act-00001").await.unwrap().status, "not_pending");
    assert_eq!(*runs.lock().unwrap(), 1);
    let result = h.last_sent("agent.action_result");
    assert_eq!(result["status"], "done");
    assert_eq!(result["summary"], "pushed");
    assert_eq!(h.audit(&[("capability", "tracker.push")]).await[0]["owner_decision"], "approved");

    h.frame("dagent", "agent.action_request", MEMBER, request("act-00002"), "a2").await;
    let rejected = h.mesh.reject(MEMBER, "act-00002").await.unwrap();
    assert_eq!(rejected.reason, Some(RefusalReason::OwnerRejected));
    assert_eq!(h.last_sent("agent.action_result")["reason"], "owner_rejected");
    assert_eq!(*runs.lock().unwrap(), 1);
}

#[tokio::test]
async fn approval_rechecks_membership() {
    let h = Harness::new().await;
    h.share().await;
    let runs = Arc::new(Mutex::new(0));
    h.mesh.registry.register(AgentCard::new("tracker", "T", vec![counting_action(runs.clone())])).unwrap();
    let request = json!({ "corr_id": "act-00003", "capability": "tracker.push", "project_ref": Harness::project().to_value() });
    h.frame("dagent", "agent.action_request", MEMBER, request, "a3").await;
    h.mesh.roster_publish(&Harness::project(), "P", None, &json!([])).await.unwrap();
    let outcome = h.mesh.approve(MEMBER, "act-00003").await.unwrap();
    assert_eq!((outcome.status.as_str(), outcome.reason), ("rejected", Some(RefusalReason::NotMember)));
    assert_eq!(*runs.lock().unwrap(), 0);
}

// ---- threads ----

#[tokio::test]
async fn a_participant_thread_is_stored_listed_and_stopped_with_a_close_to_the_opener() {
    let h = Harness::new().await;
    let project = ProjectRef::new("tracker", "t", MEMBER).unwrap();
    let roster = json!({ "project_ref": project.to_value(), "version": 1, "title": "T", "members": [{ "endpoint_id": SELF }] });
    h.mesh.roster_receive(MEMBER, &roster).await.unwrap();
    let open = json!({
        "thread_id": "thread-0001", "project_ref": project.to_value(), "participants": [format!("tracker@{SELF}")],
        "topic": "plan", "caps": { "max_turns": 2, "max_wall_s": 600 },
    });
    h.frame("dagent", "agent.thread_open", MEMBER, open.clone(), "t1").await;
    h.frame("dagent", "agent.thread_open", MEMBER, open, "t1b").await;
    let threads = h.mesh.threads_list(None).await.unwrap();
    assert_eq!(threads.len(), 1, "a duplicate open is ignored");
    assert_eq!(threads[0]["role"], "participant");
    assert_eq!(threads[0]["participants"][0], format!("tracker@{SELF}"));

    let id = threads[0]["id"].as_i64().unwrap();
    assert!(h.mesh.thread_stop(id).await.unwrap());
    assert!(!h.mesh.thread_stop(id).await.unwrap());
    let close = h.last_sent("agent.thread_close");
    assert_eq!(close["reason"], "stopped");
    assert_eq!(h.mesh.thread_show(id).await.unwrap().unwrap()["thread"]["state"], "closed");
}

// ---- tasks ----

#[tokio::test]
async fn an_assigned_task_lands_as_a_core_card_in_review_and_reports_status_after_accept() {
    let h = Harness::new().await;
    h.share().await;
    let assign = |from: &str, task_ref: &str| {
        json!({ "task_ref": task_ref, "kind": "general", "title": "Write spec", "project_ref": Harness::project().to_value(), "assigned_by": from })
    };
    h.frame("dtask", "task.assign", MEMBER, assign(MEMBER, "t-1"), "x1").await;
    assert_eq!(h.last_sent("task.ack")["accepted_by_app"], "core");
    assert_eq!(h.scalar("SELECT COUNT(*) FROM workspace_tasks WHERE json_extract(metadata, '$.p2p_task_ref') = 't-1'").await, 1);
    let inbox = h.mesh.tasks_inbox().await.unwrap();
    assert_eq!(inbox[0]["state"], "review");

    let id = inbox[0]["id"].as_i64().unwrap();
    assert_eq!(h.mesh.task_accept(id).await.unwrap().as_deref(), Some("accepted"));
    assert_eq!(h.mesh.task_accept(id).await.unwrap(), None);
    let status = h.last_sent("task.status");
    assert_eq!((status["status"].as_str(), status["seq"].as_i64()), (Some("todo"), Some(1)));

    h.frame("dtask", "task.assign", CONTACT, assign(CONTACT, "t-2"), "x2").await;
    assert_eq!(h.last_sent("task.reject")["reason"], "not_member");
    h.frame("dtask", "task.assign", MEMBER, assign(CONTACT, "t-3"), "x3").await;
    assert_eq!(h.mesh.tasks_inbox().await.unwrap().len(), 1, "assigned_by must be the sender");
}

#[tokio::test]
async fn a_handover_from_a_non_creator_waits_for_the_owner() {
    let h = Harness::new().await;
    let project = ProjectRef::new("tracker", "h", OTHER).unwrap();
    let members = json!([{ "endpoint_id": SELF }, { "endpoint_id": MEMBER }, { "endpoint_id": CONTACT }]);
    h.mesh.roster_receive(OTHER, &json!({ "project_ref": project.to_value(), "version": 1, "members": members })).await.unwrap();
    let assign = |from: &str| json!({ "task_ref": "t-h", "kind": "spec", "title": "Spec", "project_ref": project.to_value(), "assigned_by": from });
    h.frame("dtask", "task.assign", MEMBER, assign(MEMBER), "h1").await;
    h.frame("dtask", "task.assign", CONTACT, assign(CONTACT), "h2").await;
    let task = h.mesh.tasks_inbox().await.unwrap()[0].clone();
    assert_eq!(task["assigner"], MEMBER);
    assert_eq!(task["pending_handover"]["sender"], CONTACT);

    let id = task["id"].as_i64().unwrap();
    assert_eq!(h.mesh.task_decide_handover(id, true).await.unwrap().as_deref(), Some(CONTACT));
    let released = h.sent().into_iter().rev().find(|s| s.2 == "task.released").unwrap();
    assert_eq!(released.0, MEMBER);
    assert_eq!(h.mesh.task_decide_handover(id, true).await.unwrap(), None, "nothing pending any more");
}

struct PackageHandler {
    calls: Mutex<Vec<Value>>,
    fails: bool,
}

#[async_trait::async_trait]
impl dlabs_agent_mesh::tasks::TaskKindHandler for PackageHandler {
    fn slug(&self) -> String {
        "code-pkg".into()
    }

    async fn receive(&self, task: &dlabs_agent_mesh::tasks::InboxTask, repo_path: Option<String>) -> Result<String, String> {
        self.calls.lock().unwrap().push(json!(["receive", task.task_ref, repo_path]));
        if self.fails { Err("broken".into()) } else { Ok(format!("local-{}", task.task_ref)) }
    }

    async fn update(&self, _task: &dlabs_agent_mesh::tasks::InboxTask, changes: &serde_json::Map<String, Value>) -> Result<(), String> {
        self.calls.lock().unwrap().push(json!(["update", changes]));
        Ok(())
    }

    async fn unassign(&self, _task: &dlabs_agent_mesh::tasks::InboxTask, reason: &str) -> Result<(), String> {
        self.calls.lock().unwrap().push(json!(["unassign", reason]));
        Ok(())
    }
}

#[tokio::test]
async fn a_task_of_a_handled_kind_goes_to_its_package_which_reports_back_after_accepting() {
    let h = Harness::new().await;
    h.share().await;
    let handler = Arc::new(PackageHandler { calls: Mutex::new(Vec::new()), fails: false });
    h.mesh.register_task_handler("code", handler.clone()).unwrap();
    assert!(h.mesh.register_task_handler("nope", handler.clone()).is_err());
    let assign = json!({ "task_ref": "t-1", "kind": "code", "title": "Build login", "project_ref": Harness::project().to_value(), "assigned_by": MEMBER });
    h.frame("dtask", "task.assign", MEMBER, assign, "c1").await;

    assert_eq!(h.last_sent("task.ack")["accepted_by_app"], "code-pkg");
    assert_eq!(*handler.calls.lock().unwrap(), vec![json!(["receive", "t-1", null])]);
    assert_eq!(h.scalar("SELECT COUNT(*) FROM workspace_tasks").await, 0, "no core card for a handled kind");
    let task = h.mesh.tasks_inbox().await.unwrap()[0].clone();
    assert_eq!((task["state"].as_str(), task["local_ref"].as_str(), task["handler"].as_str()), (Some("review"), Some("local-t-1"), Some("code-pkg")));

    let update = json!({ "task_ref": "t-1", "seq": 1, "title": "Build sign-in", "project_ref": Harness::project().to_value() });
    h.frame("dtask", "task.update", MEMBER, update, "c2").await;
    assert_eq!(handler.calls.lock().unwrap()[1], json!(["update", { "title": "Build sign-in" }]));

    assert_eq!(h.mesh.task_package_report("code-pkg", "local-t-1", false, Some("in_progress"), None, None).await.unwrap().as_deref(), Some("review"));
    assert_eq!(h.last_sent("task.status"), Value::Null, "nothing reported while in review");
    assert_eq!(h.mesh.task_package_report("code-pkg", "local-t-1", true, Some("in_progress"), None, None).await.unwrap().as_deref(), Some("accepted"));
    let status = h.last_sent("task.status");
    assert_eq!((status["status"].as_str(), status["seq"].as_i64()), (Some("in_progress"), Some(2)));
    assert_eq!(h.mesh.task_package_report("other", "local-t-1", true, None, None, None).await.unwrap(), None);

    let unassign = json!({ "task_ref": "t-1", "seq": 2, "reason": "moved", "project_ref": Harness::project().to_value() });
    h.frame("dtask", "task.unassign", MEMBER, unassign, "c3").await;
    assert_eq!(handler.calls.lock().unwrap()[2], json!(["unassign", "moved"]));
}

#[tokio::test]
async fn a_failing_package_handler_falls_back_to_the_core_card() {
    let h = Harness::new().await;
    h.share().await;
    h.mesh.register_task_handler("code", Arc::new(PackageHandler { calls: Mutex::new(Vec::new()), fails: true })).unwrap();
    let assign = json!({ "task_ref": "t-9", "kind": "code", "title": "Fix", "project_ref": Harness::project().to_value(), "assigned_by": MEMBER });
    h.frame("dtask", "task.assign", MEMBER, assign, "f1").await;
    assert_eq!(h.last_sent("task.ack")["accepted_by_app"], "core");
    assert_eq!(h.scalar("SELECT COUNT(*) FROM workspace_tasks").await, 1);
}

// ---- presence, schedule, audit, registry, sweeper ----

#[tokio::test]
async fn presence_prefers_locked_then_manual_until_it_expires() {
    let h = Harness::new().await;
    let now = chrono::Utc::now().timestamp();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('desktop_presence', ?)")
        .bind(json!({ "state": "unlocked", "at": now }).to_string())
        .execute(h.mesh.pool().inner())
        .await
        .unwrap();
    assert_eq!(h.mesh.presence_current().await.unwrap(), "online");
    h.mesh.presence_set_manual("busy", Some(chrono::Utc::now() + chrono::Duration::minutes(5))).await.unwrap();
    assert_eq!(h.mesh.presence_current().await.unwrap(), "busy");
    h.mesh.presence_set_manual("busy", Some(chrono::Utc::now() - chrono::Duration::minutes(5))).await.unwrap();
    assert_eq!(h.mesh.presence_current().await.unwrap(), "online", "an expired status no longer counts");
    sqlx::query("UPDATE settings SET value = ? WHERE key = 'desktop_presence'")
        .bind(json!({ "state": "locked", "at": now }).to_string())
        .execute(h.mesh.pool().inner())
        .await
        .unwrap();
    h.mesh.presence_set_manual("focus", None).await.unwrap();
    assert_eq!(h.mesh.presence_current().await.unwrap(), "away");
    assert!(h.mesh.in_focus().await.unwrap(), "a manual focus survives the lock for the policy");
}

#[tokio::test]
async fn core_tasks_publish_their_due_dates_as_a_schedule_source() {
    let h = Harness::new().await;
    sqlx::query("INSERT INTO workspace_tasks (title, status, due_date) VALUES ('Ship', 'todo', '2026-11-30'), ('Later', 'todo', '2027-01-30')")
        .execute(h.mesh.pool().inner())
        .await
        .unwrap();
    assert_eq!(h.mesh.schedule.list(), vec![json!({ "id": "core.tasks", "label": "Tasks" })]);
    let out = h.mesh.schedule.items_from("core.tasks", "2026-11-01T00:00:00Z", "2026-12-01T00:00:00Z").await;
    assert_eq!(out["status"], "ok");
    assert_eq!(out["items"].as_array().unwrap().len(), 1);
    assert_eq!(out["items"][0]["due_date"], "2026-11-30");
    assert_eq!(out["items"][0]["open_intent"]["slug"], "core.tasks");
    assert_eq!(h.mesh.schedule.items_from("nope.source", "a", "b").await["status"], "unavailable");
}

#[tokio::test]
async fn a_redelivered_message_is_audited_once() {
    let h = Harness::new().await;
    let entry = || AuditEntry { message_id: Some("dagent:1".into()), ..AuditEntry::new(MEMBER, "ask", "allowed") };
    assert!(h.mesh.audit_record(entry()).await.unwrap().is_some());
    assert!(h.mesh.audit_record(entry()).await.unwrap().is_none());
    assert!(h.mesh.audit_record(AuditEntry { message_id: Some("dagent:1".into()), ..AuditEntry::new(CONTACT, "ask", "allowed") }).await.unwrap().is_some());
}

#[tokio::test]
async fn an_owner_corr_id_is_used_once_and_a_pending_read_fails() {
    let h = Harness::new().await;
    let pending: CapabilityHandler = Arc::new(|call| {
        Box::pin(async move { Ok(HandlerOutput::Result(dlabs_agent_mesh::AgentResult::new("pending", &call.corr_id, None, None))) })
    });
    h.mesh.registry.register(AgentCard::new("job", "Job", vec![
        Capability::new("job.run", Mode::Action, false, "run", pending.clone()).unwrap(),
        Capability::new("job.peek", Mode::Read, false, "peek", pending).unwrap(),
    ])).unwrap();
    let pool = h.mesh.pool().clone();
    let run = h.mesh.registry.invoke(&pool, "job.run", Default::default(), Caller::owner(), Some("corr-own-1"), None).await.unwrap().unwrap();
    assert_eq!(run.status, "pending");
    assert!(h.mesh.registry.invoke(&pool, "job.run", Default::default(), Caller::owner(), Some("corr-own-1"), None).await.is_err());
    let peek = h.mesh.registry.invoke(&pool, "job.peek", Default::default(), Caller::owner(), None, None).await.unwrap().unwrap();
    assert_eq!(peek.status, "failed");
}

#[tokio::test]
async fn the_sweeper_runs_every_step_and_announces_cards_to_roster_peers() {
    let h = Harness::new().await;
    h.share().await;
    let counts = h.mesh.sweep().await;
    assert_eq!(counts.len(), 14);
    assert!(counts.iter().all(|(_, n)| *n >= 0), "{counts:?}");
    assert_eq!(counts.iter().find(|(name, _)| *name == "cards_announced").unwrap().1, 1);
    let card = h.sent().into_iter().find(|s| s.2 == "agent.card").unwrap();
    assert_eq!(card.0, MEMBER);
    assert_eq!(card.3["agent"], "core");
    assert_eq!(h.mesh.sweep().await.iter().find(|(name, _)| *name == "cards_announced").unwrap().1, 0, "nothing changed");
}

#[tokio::test]
async fn a_card_from_a_member_is_stored_and_one_from_a_stranger_dropped() {
    let h = Harness::new().await;
    h.share().await;
    let card = json!({ "agent": "dproject", "capabilities": [{ "id": "dproject.schedule", "mode": "read", "model": false }] });
    h.frame("dagent", "agent.card", MEMBER, card.clone(), "c1").await;
    h.frame("dagent", "agent.card", CONTACT, card, "c2").await;
    assert_eq!(h.mesh.peer_cards_of(MEMBER).await.unwrap()["dproject"][0]["id"], "dproject.schedule");
    assert!(h.mesh.peer_cards_of(CONTACT).await.unwrap().is_empty());
    assert_eq!(h.audit(&[("sender", CONTACT)]).await[0]["reason"], "not_member");
}

// ---- the asking side ----

#[tokio::test]
async fn an_ask_to_a_peer_card_is_tracked_until_its_answer_arrives_once() {
    let h = Harness::new().await;
    h.share().await;
    let project = Harness::project();
    let unknown = h.mesh.client_ask(MEMBER, "tracker.status", &project, "q", Default::default(), None).await.unwrap();
    assert_eq!(unknown.status, "unavailable", "no card announced");

    let card = json!({ "agent": "tracker", "capabilities": [{ "id": "tracker.status", "mode": "read", "model": false }] });
    h.frame("dagent", "agent.card", MEMBER, card, "c1").await;
    let asked = h.mesh.client_ask(MEMBER, "tracker.status", &project, "how?", Default::default(), None).await.unwrap();
    assert_eq!(asked.status, "pending");
    assert_eq!(h.last_sent("agent.ask")["corr_id"], asked.corr_id.as_str());

    let answer = json!({ "corr_id": asked.corr_id, "status": "answered", "text": "fine", "data": { "progress": 40 } });
    h.frame("dagent", "agent.answer", CONTACT, answer.clone(), "r0").await;
    assert_eq!(h.mesh.outbound_by_ids(&[asked.corr_id.clone()], 20).await.unwrap()[0]["status"], "pending", "only the recipient may answer");
    h.frame("dagent", "agent.answer", MEMBER, answer, "r1").await;
    h.frame("dagent", "agent.answer", MEMBER, json!({ "corr_id": asked.corr_id, "status": "denied", "reason": "rate" }), "r2").await;
    let row = h.mesh.outbound_by_ids(&[asked.corr_id.clone()], 20).await.unwrap()[0].clone();
    assert_eq!((row["status"].as_str(), row["result"]["text"].as_str()), (Some("answered"), Some("fine")), "a duplicate does not overwrite");
    assert_eq!(row["result"]["data"]["progress"], 40);
}

#[tokio::test]
async fn an_action_request_expires_locally_and_a_late_result_still_wins() {
    let h = Harness::new().await;
    h.share().await;
    let card = json!({ "agent": "tracker", "capabilities": [{ "id": "tracker.push", "mode": "action", "model": false, "async_max_minutes": 5 }] });
    h.frame("dagent", "agent.card", MEMBER, card, "c1").await;
    let sent = h.mesh.client_request_action(MEMBER, "tracker.push", &Harness::project(), Default::default(), None, Some("corr-own-01")).await.unwrap();
    assert_eq!(sent.status, "pending");
    assert!(h.last_sent("agent.action_request")["deadline"].as_i64().unwrap() > chrono::Utc::now().timestamp());
    assert!(h.mesh.client_request_action(MEMBER, "tracker.push", &Harness::project(), Default::default(), None, Some("corr-own-01")).await.is_err());

    sqlx::query("UPDATE agent_outbound SET deadline_at = '2000-01-01 00:00:00'").execute(h.mesh.pool().inner()).await.unwrap();
    assert_eq!(h.mesh.client_expire_outbound(100).await.unwrap(), 1);
    let row = h.mesh.outbound_by_ids(&["corr-own-01".into()], 1).await.unwrap()[0].clone();
    assert_eq!((row["status"].as_str(), row["reason"].as_str(), row["expired_locally"].as_bool()), (Some("failed"), Some("expired"), Some(true)));

    h.frame("dagent", "agent.action_result", MEMBER, json!({ "corr_id": "corr-own-01", "status": "done", "summary": "pushed" }), "r1").await;
    let row = h.mesh.outbound_by_ids(&["corr-own-01".into()], 1).await.unwrap()[0].clone();
    assert_eq!((row["status"].as_str(), row["result"]["summary"].as_str()), (Some("done"), Some("pushed")));
    assert_eq!(h.audit(&[("decision", "late_result")]).await.len(), 1);
}

#[tokio::test]
async fn an_opened_thread_invites_its_participants_and_records_the_answered_turn() {
    let h = Harness::new().await;
    h.share().await;
    let card = json!({ "agent": "tracker", "capabilities": [{ "id": "tracker.status", "mode": "read", "model": false }] });
    h.frame("dagent", "agent.card", MEMBER, card, "c1").await;
    let caps = json!({ "max_turns": 3, "max_wall_s": 600 });
    assert!(h.mesh.thread_open(&Harness::project(), &json!(["bad"]), "t", &caps, None).await.is_err());
    let thread = h.mesh.thread_open(&Harness::project(), &json!([format!("tracker@{MEMBER}")]), "plan", &caps, None).await.unwrap();
    assert_eq!(h.last_sent("agent.thread_open")["thread_id"], thread.thread_id.as_str());

    let asked = h.mesh.thread_ask(&thread.thread_id, MEMBER, "tracker.status", "status?", Default::default()).await.unwrap();
    assert_eq!(asked.status, "pending");
    assert_eq!(h.last_sent("agent.ask")["turn"], 1);
    let answer = json!({ "corr_id": asked.corr_id, "status": "answered", "text": "on track", "thread_id": thread.thread_id, "turn": 1 });
    h.frame("dagent", "agent.answer", MEMBER, answer, "r1").await;
    let shown = h.mesh.thread_show(thread.id).await.unwrap().unwrap();
    let turns = shown["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2);
    assert!(turns.iter().any(|t| t["direction"] == "in" && t["text"] == "on track"));
}

#[tokio::test]
async fn a_legacy_query_waits_for_its_reply() {
    let h = Harness::new().await;
    let mesh = h.mesh.clone();
    let asking = tokio::spawn(async move { mesh.legacy_ask(MEMBER, "hi?", std::time::Duration::from_secs(5)).await });
    let mut id = Value::Null;
    for _ in 0..100 {
        if let Some(sent) = h.sent().into_iter().find(|s| s.2 == "query") {
            id = sent.3["from"].clone();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(id, SELF);
    let sent_id = h.node.ids.lock().unwrap().iter().rev().find(|i| i.starts_with(SELF)).cloned().unwrap();
    h.frame("dagent", "reply", MEMBER, json!({ "in_reply_to": sent_id, "answer": "hello" }), "q1").await;
    assert_eq!(asking.await.unwrap().as_deref(), Some("hello"));
    assert_eq!(h.mesh.legacy_ask(MEMBER, "again?", std::time::Duration::from_millis(50)).await, None, "no reply: times out");
}

#[tokio::test]
async fn a_legacy_query_from_a_stranger_is_refused_and_audited_while_a_member_is_answered() {
    let h = Harness::new().await;
    h.share().await;
    assert_eq!(h.mesh.legacy_query_gate(CONTACT, Some("q-1")).await.unwrap(), Some(RefusalReason::NotMember));
    assert_eq!(h.mesh.legacy_query_gate(MEMBER, Some("q-2")).await.unwrap(), None);
    let rows = h.audit(&[("kind", "legacy_query")]).await;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0]["sender"].as_str(), rows[0]["decision"].as_str(), rows[0]["reason"].as_str()), (Some(CONTACT), Some("denied"), Some("not_member")));
    assert_eq!(rows[0]["message_id"], "dagent:q-1");

    h.mesh.legacy_reply(MEMBER, "q-2", "busy today").await.unwrap();
    let reply = h.sent().into_iter().find(|s| s.2 == "reply").unwrap();
    assert_eq!((reply.0.as_str(), reply.1.as_str()), (MEMBER, "dagent"));
    assert_eq!(reply.3, json!({ "in_reply_to": "q-2", "answer": "busy today" }));
}

#[tokio::test]
async fn policy_uses_only_manifest_gates_and_their_configured_ranges() {
    use dlabs_agent_mesh::PolicyGates;

    // Core installs no package capability gates of its own.
    let bare = PolicyGates::default();
    let stale = PolicyRequest::new(MEMBER, "action", Harness::project(), "dcode.audit_repo")
        .with_args(json!({}).as_object().unwrap().clone());
    assert!(!bare.refuses(&stale), "core must not hardcode package gates");
    assert!(!bare.is_repo_scoped("dcode.activity"), "repo scope comes from the manifest");

    let h = Harness::new().await;
    h.mesh
        .roster_publish(&Harness::project(), "P", Some("https://github.com/o/r"), &json!([{ "endpoint_id": MEMBER }]))
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    h.mesh.repo_confirm(&Harness::project(), dir.path().to_str().unwrap()).await.unwrap();

    h.mesh
        .registry
        .register(AgentCard::new(
            "dcode",
            "DCode",
            vec![
                Capability::new("dcode.activity", Mode::Read, false, "a", handler(json!({ "text": "ok" }))).unwrap(),
                Capability::new("dcode.stage", Mode::Action, false, "stage", handler(json!({ "summary": "done" }))).unwrap(),
            ],
        ))
        .unwrap();
    h.mesh
        .registry
        .register(AgentCard::new(
            "dproject",
            "DProject",
            vec![
                Capability::new("dproject.member_activity", Mode::Read, false, "m", handler(json!({ "text": "ok" }))).unwrap(),
                Capability::new("dproject.schedule", Mode::Read, false, "s", handler(json!({ "text": "ok" }))).unwrap(),
            ],
        ))
        .unwrap();

    // Mirrors the `gate`/`gate_max_days` keys the package manifests register.
    h.mesh.gates.reads_repo("dcode.activity");
    h.mesh.gates.reads_repo("dcode.stage");
    h.mesh.gates.register_rule("dcode.activity", "date_range", Some(366));
    h.mesh.gates.register_rule("dproject.member_activity", "date_range", Some(92));
    h.mesh.gates.register_rule("dproject.schedule", "date_range", Some(92));

    let ask_with = |cap: &str, args: serde_json::Map<String, Value>| PolicyRequest::new(MEMBER, "ask", Harness::project(), cap).with_args(args);
    let bad_order: serde_json::Map<String, Value> = json!({ "since": "2026-11-10", "until": "2026-11-01" }).as_object().unwrap().clone();
    let bad_date: serde_json::Map<String, Value> = json!({ "since": "last week" }).as_object().unwrap().clone();
    let dcode_year: serde_json::Map<String, Value> = json!({ "since": "2026-01-01", "until": "2027-01-01" }).as_object().unwrap().clone();
    let dcode_over: serde_json::Map<String, Value> = json!({ "since": "2026-01-01", "until": "2027-01-02" }).as_object().unwrap().clone();
    let dproj_quarter: serde_json::Map<String, Value> = json!({ "since": "2026-01-01", "until": "2026-04-02" }).as_object().unwrap().clone();
    let dproj_over: serde_json::Map<String, Value> = json!({ "since": "2026-01-01", "until": "2026-04-03" }).as_object().unwrap().clone();
    assert_eq!(h.mesh.decide(&ask_with("dcode.activity", bad_order.clone())).await.unwrap().reason, Some(RefusalReason::PackageGate));
    assert_eq!(h.mesh.decide(&ask_with("dcode.activity", bad_date)).await.unwrap().reason, Some(RefusalReason::PackageGate));
    assert_eq!(h.mesh.decide(&ask_with("dcode.activity", dcode_year.clone())).await.unwrap().outcome, "allow");
    assert_eq!(h.mesh.decide(&ask_with("dcode.activity", dcode_over)).await.unwrap().reason, Some(RefusalReason::PackageGate));
    assert_eq!(h.mesh.decide(&ask_with("dproject.member_activity", dproj_quarter.clone())).await.unwrap().outcome, "allow");
    assert_eq!(h.mesh.decide(&ask_with("dproject.member_activity", dproj_over)).await.unwrap().reason, Some(RefusalReason::PackageGate));
    assert_eq!(h.mesh.decide(&ask_with("dproject.schedule", bad_order)).await.unwrap().reason, Some(RefusalReason::PackageGate));

    // A supplied `repo` must match the confirmed remote for repo-scoped actions.
    let action = |cap: &str, args: Value| PolicyRequest::new(MEMBER, "action", Harness::project(), cap).with_args(args.as_object().unwrap().clone());
    assert_eq!(
        h.mesh.decide(&action("dcode.stage", json!({ "repo": "git@evil.test:x/y.git" }))).await.unwrap().reason,
        Some(RefusalReason::RepoMismatch)
    );
    assert_eq!(
        h.mesh.decide(&action("dcode.stage", json!({ "repo": ["not-string"] }))).await.unwrap().reason,
        Some(RefusalReason::RepoMismatch)
    );
    assert_eq!(h.mesh.decide(&action("dcode.stage", json!({ "repo": "git@github.com:o/r.git" }))).await.unwrap().outcome, "queue");
}

#[tokio::test]
async fn model_answers_issue_scoped_tokens_and_isolate_thread_sessions_for_tools() {
    use dlabs_agent_mesh::answering::{AnswerError, IsolatedAnswerer};
    use dlabs_agent_mesh::{AgentCall, ScopedCall, ScopedToolSpec};

    struct Capture(Arc<Mutex<Vec<(String, Value)>>>);
    #[async_trait::async_trait]
    impl IsolatedAnswerer for Capture {
        async fn answer(&self, session_key: &str, _q: &str, context: &Value) -> Result<serde_json::Map<String, Value>, AnswerError> {
            self.0.lock().unwrap().push((session_key.to_string(), context.clone()));
            Ok(json!({ "text": "ok", "cost": 0.01 }).as_object().cloned().unwrap())
        }
    }

    let h = Harness::new().await;
    h.share().await;
    h.mesh.set_scoped_mcp_url("http://127.0.0.1:8123/mcp/agent").unwrap();
    assert!(h.mesh.set_scoped_mcp_url("https://os.example.test/mcp/agent").is_err(), "non-loopback refused");

    let calls = Arc::new(Mutex::new(Vec::new()));
    h.mesh.set_answerer(Arc::new(Capture(calls.clone())));

    let spec = ScopedToolSpec {
        name: "scoped_probe".into(),
        description: "Probe".into(),
        input_schema: json!({ "type": "object", "properties": {} }),
    };
    h.mesh
        .registry
        .register(AgentCard::new(
            "tracker",
            "Tracker",
            vec![
                Capability::new("tracker.summary", Mode::Read, true, "s", handler(json!({}))).unwrap().scoped_tools(vec![spec]),
                Capability::new("tracker.plain", Mode::Read, true, "p", handler(json!({}))).unwrap(),
            ],
        ))
        .unwrap();

    let call = |cap: &str, thread: Option<&str>| AgentCall {
        capability: cap.into(),
        args: json!({ "_repo_path": "/work/app" }).as_object().unwrap().clone(),
        caller: Caller::peer(MEMBER, Harness::project(), thread.map(str::to_string)),
        corr_id: "c1".into(),
        question: Some("What changed?".into()),
    };

    h.mesh.model_answer(&call("tracker.summary", None), "Only P.").await.unwrap();
    h.mesh.model_answer(&call("tracker.summary", None), "Only P.").await.unwrap();
    h.mesh.model_answer(&call("tracker.summary", Some("thread-1")), "Only P.").await.unwrap();
    h.mesh.model_answer(&call("tracker.plain", Some("thread-1")), "Only P.").await.unwrap();

    let recorded = calls.lock().unwrap().clone();
    assert_eq!(recorded.len(), 4);
    let t1 = recorded[0].1["mcp"]["token"].as_str().unwrap();
    let t2 = recorded[1].1["mcp"]["token"].as_str().unwrap();
    let t3 = recorded[2].1["mcp"]["token"].as_str().unwrap();
    assert_eq!(t1, t2, "reuses live token within same session & scope");
    assert_ne!(t1, t3);
    assert!(recorded[3].1.get("mcp").is_none(), "no mcp config when capability has no scoped tools");
    assert_ne!(recorded[2].0, recorded[3].0, "scoped-tool capability gets its own session inside a thread");

    // Token resolves while valid, and fails once project becomes private or expired rows are pruned.
    let resolved = h.mesh.scoped_token_resolve(t1).await.unwrap().unwrap();
    assert_eq!(resolved.repo_path.as_deref(), Some("/work/app"));
    h.mesh.set_private(&Harness::project(), true).await.unwrap();
    assert!(h.mesh.scoped_token_resolve(t1).await.unwrap().is_none());

    // Re-issue after unprivatizing and confirm prune only removes expired tokens.
    h.mesh.set_private(&Harness::project(), false).await.unwrap();
    let live = h.mesh
        .scoped_token_issue(
            "agent:other",
            &ScopedCall { capability: "tracker.summary".into(), sender: MEMBER.into(), project: Harness::project(), thread_id: None, repo_path: None },
        )
        .await
        .unwrap();
    sqlx::query("INSERT INTO agent_scoped_tokens (token_hash, token, session_key, capability, sender, project_key, project_ref, expires_at) VALUES (?, ?, 's', 'tracker.summary', ?, ?, ?, '2000-01-01 00:00:00')")
        .bind("deadhash")
        .bind("dead")
        .bind(MEMBER)
        .bind(Harness::project().key())
        .bind(Harness::project().to_value().to_string())
        .execute(h.mesh.pool().inner())
        .await
        .unwrap();
    assert_eq!(h.mesh.scoped_token_prune().await.unwrap(), 1);
    assert!(h.mesh.scoped_token_resolve(&live).await.unwrap().is_some());

    let stored: String = sqlx::query_scalar("SELECT token FROM agent_scoped_tokens WHERE session_key = 'agent:other'")
        .fetch_one(h.mesh.pool().inner())
        .await
        .unwrap();
    assert_ne!(stored, live, "scoped tokens are sealed at rest");
    assert_eq!(h.mesh.encrypter().decrypt_string(&stored).unwrap(), live);
}
