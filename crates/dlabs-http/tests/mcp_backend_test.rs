#![allow(clippy::unwrap_used)]

use dlabs_db::DbPool;
use dlabs_http::AppState;
use dlabs_http::mcp::CoreMcpBackend;
use dlabs_mcp::{ActivityFilter, CoreBackend, NewArtifact, NewTask, NewWorkflow, TaskChanges, TaskQuery, WorkflowKey};
use serde_json::{Map, Value, json};
use sqlx::Row;

struct Harness {
    backend: CoreMcpBackend,
    pool: DbPool,
    _tmp: tempfile::TempDir,
}

async fn harness() -> Harness {
    let tmp = tempfile::tempdir().unwrap();
    let pool = DbPool::connect(tmp.path().join("db.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    let state = AppState::new().with_db_pool(pool.clone()).with_workspace_root(tmp.path().to_path_buf());
    Harness { backend: CoreMcpBackend::new(state), pool, _tmp: tmp }
}

fn new_task(title: &str) -> NewTask {
    NewTask { title: title.into(), priority: "high".into(), ..Default::default() }
}

#[tokio::test]
async fn tasks_persist_and_track_completion() {
    let h = harness().await;
    let task = h
        .backend
        .create_task(NewTask { tags: Some(vec![json!("a")]), due_date: Some("2026-12-01".into()), ..new_task("Write spec") })
        .await
        .unwrap();
    let id = task["id"].as_i64().unwrap();
    assert_eq!(task["status"], "todo");
    assert_eq!(task["tags"], json!(["a"]));
    h.backend.create_task(new_task("Other")).await.unwrap();

    let row = sqlx::query("SELECT title, status, priority FROM workspace_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert_eq!(row.get::<String, _>("title"), "Write spec");
    assert_eq!(row.get::<String, _>("priority"), "high");
    let logged: i64 = sqlx::query_scalar("SELECT count(*) FROM workspace_activities").fetch_one(h.pool.inner()).await.unwrap();
    assert_eq!(logged, 0);

    let page = h.backend.list_tasks(TaskQuery { status: Some("todo".into()), priority: None, limit: 1 }).await.unwrap();
    assert_eq!(page.tasks.len(), 1);
    assert_eq!(page.summary["total"], 2);
    assert_eq!(page.summary["todo"], 2);

    let done = h
        .backend
        .update_task(id, TaskChanges { status: Some("done".into()), description: Some(Some("x".into())), ..Default::default() })
        .await
        .unwrap();
    assert_eq!(done["status"], "done");
    assert_eq!(done["description"], "x");
    let completed: Option<String> = sqlx::query_scalar("SELECT completed_at FROM workspace_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert!(completed.is_some());

    let reopened = h
        .backend
        .update_task(id, TaskChanges { status: Some("in_progress".into()), peer_data: true, ..Default::default() })
        .await
        .unwrap();
    assert_eq!(reopened["status"], "in_progress");
    let cleared: Option<String> = sqlx::query_scalar("SELECT completed_at FROM workspace_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert!(cleared.is_none());
    let metadata: String = sqlx::query_scalar("SELECT metadata FROM workspace_tasks WHERE id = ?")
        .bind(id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&metadata).unwrap()["p2p_peer_data"], true);

    assert_eq!(h.backend.find_task(id).await.unwrap().unwrap()["status"], "in_progress");
    assert!(h.backend.find_task(9999).await.unwrap().is_none());
    assert_eq!(h.backend.update_task(9999, TaskChanges::default()).await.unwrap_err(), "Task with ID 9999 not found.");
}

#[tokio::test]
async fn delegate_to_unknown_peer_fails() {
    let h = harness().await;
    let id = h.backend.create_task(new_task("Ship")).await.unwrap()["id"].as_i64().unwrap();
    assert!(h.backend.delegate_task(id, "nobody", None).await.is_err());
    assert!(h.backend.delegate_task(id, &"c".repeat(64), None).await.is_err());
}

#[tokio::test]
async fn workflow_advances_and_stores_artifacts() {
    let h = harness().await;
    let mut context = Map::new();
    context.insert("step_outputs".into(), json!({}));
    let wf = h
        .backend
        .create_workflow(
            NewWorkflow { title: "Build".into(), initial_context: context, created_by: "Agent X".into(), ..Default::default() },
            true,
        )
        .await
        .unwrap();
    let id = wf["id"].as_i64().unwrap();
    let uuid = wf["uuid"].as_str().unwrap().to_string();
    assert_eq!(wf["created_by"], "Agent X");
    assert_eq!(wf["context"]["p2p_peer_data"], true);
    assert_eq!(wf["steps"].as_array().unwrap().len(), 4);

    let advanced = h.backend.advance_workflow(id, json!({ "ok": 1 }), false).await.unwrap();
    assert_eq!(advanced.delegation, "assigned_to_local_task");
    assert_eq!(advanced.workflow["current_step_index"], 1);
    assert_eq!(advanced.workflow["status"], "active");
    let task_id = advanced.workflow["steps"][1]["task_id"].as_i64().unwrap();
    let status: String = sqlx::query_scalar("SELECT status FROM workspace_tasks WHERE id = ? AND workflow_id = ?")
        .bind(task_id)
        .bind(id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert_eq!(status, "todo");

    let again = h.backend.advance_workflow(id, json!({}), false).await.unwrap();
    assert_eq!(again.workflow["current_step_index"], 2);
    let status: String = sqlx::query_scalar("SELECT status FROM workspace_tasks WHERE id = ?")
        .bind(task_id)
        .fetch_one(h.pool.inner())
        .await
        .unwrap();
    assert_eq!(status, "done");

    let found = h.backend.find_workflow(WorkflowKey::Uuid(uuid.clone())).await.unwrap().unwrap();
    assert_eq!(found["id"], id);
    assert!(h.backend.find_workflow(WorkflowKey::Id(id)).await.unwrap().is_some());
    let page = h.backend.list_workflows(Some("active")).await.unwrap();
    assert_eq!(page.workflows.len(), 1);
    assert_eq!(page.summary["total"], 1);

    let art = h
        .backend
        .store_artifact(NewArtifact {
            workflow_uuid: uuid.clone(),
            name: "notes.md".into(),
            content: "abcdefghij".into(),
            task_id: Some(424242),
            creator_name: "Agent X".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(art["mime_type"], "text/markdown");
    assert_eq!(art["is_textual"], true);
    assert_eq!(art["formatted_size"], "10 B");
    assert!(art["task_id"].is_null());
    let art_uuid = art["uuid"].as_str().unwrap();

    let listed = h.backend.list_artifacts(id).await.unwrap();
    assert_eq!(listed.len(), 1);
    let by_hash = h.backend.find_artifact(art["hash"].as_str().unwrap()).await.unwrap().unwrap();
    assert_eq!(by_hash["uuid"], art_uuid);

    let preview = h.backend.preview_artifact(art_uuid, 4).await.unwrap();
    assert_eq!(preview["content"], "abcd");
    assert_eq!(preview["truncated"], true);
    assert_eq!(preview["total_chars"], 10);
    assert!(h.backend.store_artifact(NewArtifact { workflow_uuid: "missing".into(), name: "a".into(), ..Default::default() }).await.is_err());

    let agent_workflow = h
        .backend
        .activities(ActivityFilter {
            entity_type: Some("workflow".into()),
            actor_type: Some("agent".into()),
            limit: 10,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(agent_workflow.len(), 1);
    assert_eq!(agent_workflow[0]["activity_type"], "workflow_started");
    assert_eq!(agent_workflow[0]["actor_name"], "Agent X");
    let artifacts = h
        .backend
        .activities(ActivityFilter { entity_type: Some("artifact".into()), limit: 10, ..Default::default() })
        .await
        .unwrap();
    assert_eq!(artifacts.len(), 1);
    let limited = h.backend.activities(ActivityFilter { limit: 2, ..Default::default() }).await.unwrap();
    assert_eq!(limited.len(), 2);
}

#[tokio::test]
async fn settings_round_trip() {
    let h = harness().await;
    assert!(h.backend.setting("mcp_test").await.is_none());
    h.backend.put_setting("mcp_test", &json!({ "a": [1, 2] })).await.unwrap();
    assert_eq!(h.backend.setting("mcp_test").await.unwrap(), json!({ "a": [1, 2] }));
}

#[tokio::test]
async fn p2p_facade_without_node() {
    let h = harness().await;
    assert!(h.backend.p2p_ca_status().await.unwrap().is_object());
    assert!(h.backend.p2p_peer_agents().await.is_ok());
    assert!(h.backend.p2p_mailbox_diagnostics().await.is_ok());
    assert!(h.backend.session_peer_data("s1").await.is_none());
}
