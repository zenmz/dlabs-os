#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_agent_mesh::audit::AgentAuditLog;
use dlabs_agent_mesh::policy::{
    ApprovalQueue, ApprovalTokens, ContactOverrides, PrivateProjects, QueuedAction, RepoBindings,
};
use dlabs_agent_mesh::presence::PresenceService;
use dlabs_agent_mesh::project_ref::ProjectRef;
use dlabs_agent_mesh::routes::{AgentMeshState, agent_mesh_router};
use dlabs_agent_mesh::schedule::{ScheduleItem, ScheduleSources};
use dlabs_agent_mesh::tasks::{TaskAssignPayload, TaskInbox, TaskKind};
use dlabs_agent_mesh::threads::AgentThreads;
use reqwest::StatusCode;
use serde_json::json;
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::test]
async fn test_agent_mesh_http_routes() {
    let tokens = Arc::new(ApprovalTokens::new());
    let queue = Arc::new(ApprovalQueue::new(tokens));
    let overrides = Arc::new(ContactOverrides::new());
    let privates = Arc::new(PrivateProjects::new());
    let repo_bindings = Arc::new(RepoBindings::new());
    let audit_log = Arc::new(AgentAuditLog::new());
    let threads = Arc::new(AgentThreads::new());
    let task_inbox = Arc::new(TaskInbox::new());
    let presence = Arc::new(PresenceService::new());
    let schedule = Arc::new(ScheduleSources::new());

    // Register a sample schedule source
    schedule.register(
        "core.tasks",
        "Core Tasks",
        Arc::new(|from, to| {
            vec![ScheduleItem {
                ref_id: "task-1".to_string(),
                title: format!("Plan for {from} to {to}"),
                all_day: true,
                starts_at: from.to_string(),
                ends_at: Some(to.to_string()),
                status: Some("todo".to_string()),
                open_intent: None,
            }]
        }),
    );

    let state = AgentMeshState {
        approval_queue: queue.clone(),
        contact_overrides: overrides.clone(),
        private_projects: privates.clone(),
        repo_bindings: repo_bindings.clone(),
        audit_log: audit_log.clone(),
        threads: threads.clone(),
        task_inbox: task_inbox.clone(),
        presence: presence.clone(),
        schedule: schedule.clone(),
    };

    let app = agent_mesh_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let base = format!("http://{addr}");
    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let pref = ProjectRef::new("dproject", "http-proj", ep).unwrap();
    let now = chrono::Utc::now().timestamp();

    // 1. GET /api/agent-mesh/queue initially empty
    let resp = client.get(format!("{base}/api/agent-mesh/queue")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 0);

    // Queue an action and approve it
    queue
        .queue(QueuedAction {
            sender: ep.to_string(),
            corr_id: "corr-http-1".to_string(),
            thread_id: None,
            project_ref: pref.clone(),
            capability: "dproject.test".to_string(),
            args: json!({}),
            created_at: now,
            deadline_at: Some(now + 1000),
            state: "pending".to_string(),
        })
        .unwrap();

    let resp = client.get(format!("{base}/api/agent-mesh/queue")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    // POST /api/agent-mesh/queue/{corr_id}/approve
    let resp = client
        .post(format!("{base}/api/agent-mesh/queue/corr-http-1/approve"))
        .json(&json!({ "sender": ep }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["status"], "approved");

    // 2. Overrides: GET & PUT
    let resp = client.get(format!("{base}/api/agent-mesh/overrides")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = client
        .put(format!("{base}/api/agent-mesh/overrides/{ep}"))
        .json(&json!({ "deny": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["deny"], true);

    // 3. Private project PUT
    let resp = client
        .put(format!("{base}/api/agent-mesh/private"))
        .json(&json!({ "project_ref": pref, "private": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["private"], true);

    // 4. Repo bindings GET, PUT, DELETE
    let resp = client
        .put(format!("{base}/api/agent-mesh/repo-bindings"))
        .json(&json!({ "project_ref": pref, "path": "/local/repo" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = client.get(format!("{base}/api/agent-mesh/repo-bindings")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    let resp = client
        .delete(format!("{base}/api/agent-mesh/repo-bindings"))
        .json(&json!({ "project_ref": pref }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 5. Presence GET & PUT
    let resp = client.get(format!("{base}/api/agent-mesh/presence")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["presence"], "online");

    let resp = client
        .put(format!("{base}/api/agent-mesh/presence"))
        .json(&json!({ "status": "busy", "until": now + 600 }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["presence"], "busy");

    // 6. Schedule sources GET & items GET
    let resp = client.get(format!("{base}/api/agent-mesh/schedule/sources")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = client
        .get(format!("{base}/api/agent-mesh/schedule/sources/core.tasks?from=2026-11-24&to=2026-11-25"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    // 7. Tasks: GET /tasks, accept, reject, handover
    let task = task_inbox
        .receive_assign(
            TaskAssignPayload {
                task_ref: "task-http-1".to_string(),
                kind: TaskKind::General,
                title: "Test Task".to_string(),
                description: None,
                due: None,
                project_ref: pref.clone(),
                repo_hint: None,
                assigned_by: ep.to_string(),
                assigned_by_name: None,
            },
            now,
        )
        .unwrap();

    let resp = client.get(format!("{base}/api/agent-mesh/tasks")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["items"].as_array().unwrap().len(), 1);

    let resp = client
        .post(format!("{base}/api/agent-mesh/tasks/{}/accept", task.id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["state"], "accepted");

    // 8. Threads: GET /threads, GET /threads/{id}, POST stop
    let thread = threads
        .open(
            "th-http-1",
            ep,
            "opener",
            pref,
            vec![],
            "HTTP Thread",
            Some(10),
            Some(3600),
            now,
        )
        .unwrap();

    let resp = client.get(format!("{base}/api/agent-mesh/threads")).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = client.get(format!("{base}/api/agent-mesh/threads/{}", thread.id)).send().await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = client
        .post(format!("{base}/api/agent-mesh/threads/{}/stop", thread.id))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["state"], "closed");
}
