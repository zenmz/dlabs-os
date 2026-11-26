#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{FakeBackend, chat, untracked};
use dlabs_mcp::{register_all_core_tools, ChatScope, ToolRegistry, PEER_DATA_KEY};
use serde_json::{json, Value};

fn registry() -> ToolRegistry {
    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);
    registry
}

fn body(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_marked_chat_is_offered_only_read_only_and_peer_aware_tools() {
    let registry = registry();
    assert_eq!(registry.offered_tools(&dlabs_mcp::McpToggles::default(), false).len(), 27);

    let names: Vec<String> = registry.offered_tools(&dlabs_mcp::McpToggles::default(), true).into_iter().map(|t| t.name).collect();
    for hidden in [
        "desktop.set_background",
        "desktop.set_theme",
        "p2p.connect_via_pairing_code",
        "p2p.create_pairing_code",
        "system.restart_daemon",
        "task.delegate_to_peer",
        "widget.set_position",
        "widget.set_size",
        "dsystem.uninstall",
    ] {
        assert!(!names.contains(&hidden.to_string()), "{hidden} must be hidden");
    }
    for offered in [
        "task.create",
        "task.update",
        "workflow.advance",
        "workflow.attach_artifact",
        "workflow.create",
        "task.list",
        "workspace.audit_log",
        "dsystem.list_items",
    ] {
        assert!(names.contains(&offered.to_string()), "{offered} must stay");
    }
    assert_eq!(names.len(), 18);
}

#[tokio::test]
async fn a_marked_chat_cannot_call_a_hidden_writer() {
    let backend = FakeBackend::shared();
    let ctx = chat(&backend, "s1", true);
    let err = registry().call_tool("desktop.set_theme", &ctx, &json!({ "theme": "light" }), &dlabs_mcp::McpToggles::default()).await.unwrap_err();
    assert_eq!(err.message, "Tool [desktop.set_theme] not found.");
    assert!(backend.settings.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_task_written_from_a_marked_chat_carries_the_peer_stamp() {
    let backend = FakeBackend::shared();
    let res = registry().call_tool("task.create", &chat(&backend, "s1", true), &json!({ "title": "Peer task" }), &dlabs_mcp::McpToggles::default()).await.unwrap();
    assert!(!res.is_error);
    assert_eq!(body(&res.content[0].text)["task"]["metadata"][PEER_DATA_KEY], true);

    let res = registry().call_tool("task.create", &chat(&backend, "s2", false), &json!({ "title": "Own task" }), &dlabs_mcp::McpToggles::default()).await.unwrap();
    assert!(body(&res.content[0].text)["task"]["metadata"].get(PEER_DATA_KEY).is_none());
}

#[tokio::test]
async fn reading_peer_content_marks_the_chat_for_good() {
    let backend = FakeBackend::shared().with_session("s1", false);
    backend.peer_agents.lock().unwrap().push(json!({ "endpoint_id": "e", "role": "qa" }));
    let ctx = chat(&backend, "s1", false);

    let res = registry().call_tool("p2p.list_peer_agents", &ctx, &json!({}), &dlabs_mcp::McpToggles::default()).await.unwrap();
    assert_eq!(body(&res.content[0].text)["count"], 1);
    assert!(ctx.tracked_taint());
    assert!(backend.session_marked("s1"));

    let resolved = ChatScope::resolve(Some("s1"), backend.as_ref()).await;
    assert!(resolved.tainted);
}

#[tokio::test]
async fn sends_toward_peers_refuse_a_caller_that_is_not_an_assistant_chat() {
    let backend = FakeBackend::shared();
    backend.create_task_row("Ship").await;
    let res = registry().call_tool("task.delegate_to_peer", &untracked(&backend), &json!({ "id": 1, "peer": "Rina" }), &dlabs_mcp::McpToggles::default())
        .await
        .unwrap();
    assert!(res.is_error);
    assert!(res.content[0].text.contains("cannot send tasks to peers"));
    assert!(backend.delegations.lock().unwrap().is_empty());

    let res = registry().call_tool("task.delegate_to_peer", &chat(&backend, "s1", false), &json!({ "id": 1, "peer": "Rina" }), &dlabs_mcp::McpToggles::default())
        .await
        .unwrap();
    assert!(!res.is_error, "{}", res.content[0].text);
    assert_eq!(backend.delegations.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_owner_client_keeps_desktop_writers() {
    let backend = FakeBackend::shared();
    let res = registry().call_tool("desktop.set_theme", &untracked(&backend), &json!({ "theme": "dark" }), &dlabs_mcp::McpToggles::default()).await.unwrap();
    assert!(!res.is_error);
    assert_eq!(backend.settings.lock().unwrap()["desktop_theme"], "dark");
}

#[tokio::test]
async fn unknown_and_contact_sessions_count_as_marked() {
    let backend = FakeBackend::shared();
    assert!(ChatScope::resolve(Some("unknown"), backend.as_ref()).await.tainted);
    assert!(ChatScope::resolve(Some("p2p-delegate:x"), backend.with_session("p2p-delegate:x", false).as_ref()).await.tainted);
    assert!(!ChatScope::resolve(Some("clean"), backend.with_session("clean", false).as_ref()).await.tainted);
    assert_eq!(ChatScope::resolve(None, backend.as_ref()).await, ChatScope::untracked());
}
