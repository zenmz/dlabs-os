#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_mcp::{register_all_core_tools, ToolContext, ToolRegistry};
use serde_json::json;

#[tokio::test]
async fn test_peer_guardrail_filtering() {
    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);

    // 1. Untainted: all 25 tools offered
    let untainted_tools = registry.offered_tools(false);
    assert_eq!(untainted_tools.len(), 25);

    // 2. Tainted: only read-only or allowed_with_peer_data
    // 11 read-only: desktop.get_preferences, desktop.list_installed_packages, p2p.ca_status,
    //               p2p.list_peer_agents, p2p.mailbox_diagnostics, system.health_check,
    //               task.list, workflow.get_artifact, workflow.list, workflow.list_artifacts,
    //               workflow.status, workspace.audit_log (wait, 12 read-only tools!)
    // 5 allowed_with_peer_data: task.create, task.update, workflow.advance, workflow.attach_artifact, workflow.create
    let tainted_tools = registry.offered_tools(true);
    let tainted_names: Vec<String> = tainted_tools.iter().map(|t| t.name.clone()).collect();

    // Verify 8/9 non-allowed writers are excluded
    assert!(!tainted_names.contains(&"desktop.set_background".to_string()));
    assert!(!tainted_names.contains(&"desktop.set_theme".to_string()));
    assert!(!tainted_names.contains(&"p2p.connect_via_pairing_code".to_string()));
    assert!(!tainted_names.contains(&"p2p.create_pairing_code".to_string()));
    assert!(!tainted_names.contains(&"system.restart_daemon".to_string()));
    assert!(!tainted_names.contains(&"task.delegate_to_peer".to_string()));
    assert!(!tainted_names.contains(&"widget.set_position".to_string()));
    assert!(!tainted_names.contains(&"widget.set_size".to_string()));

    // Verify allowed-with-peer-data tools are included
    assert!(tainted_names.contains(&"task.create".to_string()));
    assert!(tainted_names.contains(&"task.update".to_string()));
    assert!(tainted_names.contains(&"workflow.advance".to_string()));
    assert!(tainted_names.contains(&"workflow.attach_artifact".to_string()));
    assert!(tainted_names.contains(&"workflow.create".to_string()));

    // Verify read-only tools are included
    assert!(tainted_names.contains(&"desktop.get_preferences".to_string()));
    assert!(tainted_names.contains(&"task.list".to_string()));
    assert!(tainted_names.contains(&"system.health_check".to_string()));
    assert!(tainted_names.contains(&"workspace.audit_log".to_string()));
}

#[tokio::test]
async fn test_peer_guardrail_call_rejection() {
    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);

    let ctx = ToolContext::new();
    ctx.set_tainted(true);

    // 1. Calling desktop.set_theme while tainted is rejected
    let res = registry
        .call_tool("desktop.set_theme", &ctx, &json!({ "theme": "light" }))
        .await
        .expect("Call should return ToolCallResult");
    assert!(res.is_error);
    assert!(res.content[0].text.contains("data from other people"));

    // 2. Calling widget.set_position while tainted is rejected
    let res = registry
        .call_tool("widget.set_position", &ctx, &json!({ "key": "ai-chat:panel", "col": 5, "row": 5 }))
        .await
        .expect("Call should return ToolCallResult");
    assert!(res.is_error);

    // 3. Calling task.create while tainted SUCCEEDS
    let res = registry
        .call_tool("task.create", &ctx, &json!({ "title": "Peer-safe task" }))
        .await
        .expect("Call should succeed");
    assert!(!res.is_error);

    // 4. Calling desktop.get_preferences while tainted SUCCEEDS
    let res = registry
        .call_tool("desktop.get_preferences", &ctx, &json!({}))
        .await
        .expect("Call should succeed");
    assert!(!res.is_error);
}
