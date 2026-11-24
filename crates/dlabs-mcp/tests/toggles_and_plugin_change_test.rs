#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use dlabs_events::PluginChanged;
use dlabs_mcp::{
    register_all_core_tools, McpServer, ToolCallResult, ToolContext, ToolRegistry,
};
use serde_json::json;

#[tokio::test]
async fn test_mcp_toggle_store() {
    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);

    // Initial state: 25 tools
    assert_eq!(registry.offered_tools(false).len(), 25);

    // Disable a single tool
    registry
        .toggles()
        .set_tool_enabled("desktop.get_preferences", false);
    assert!(!registry.toggles().is_tool_enabled("desktop.get_preferences"));
    assert_eq!(registry.offered_tools(false).len(), 24);

    // Re-enable
    registry
        .toggles()
        .set_tool_enabled("desktop.get_preferences", true);
    assert!(registry.toggles().is_tool_enabled("desktop.get_preferences"));
    assert_eq!(registry.offered_tools(false).len(), 25);

    // Disable globally
    registry.toggles().set_global_enabled(false);
    assert_eq!(registry.offered_tools(false).len(), 0);

    // Re-enable globally
    registry.toggles().set_global_enabled(true);
    assert_eq!(registry.offered_tools(false).len(), 25);
}

#[tokio::test]
async fn test_guest_tools_and_plugin_changed_invalidation() {
    let registry = Arc::new(ToolRegistry::new());
    register_all_core_tools(&registry);

    let ctx = ToolContext::new();
    let server = McpServer::new(registry.clone(), ctx.clone());

    // Register a package guest tool
    registry.register_guest_tool(
        "dwebenv",
        "dwebenv.health_summary",
        "Checks DWebEnv operational status",
        json!({ "type": "object", "properties": {} }),
        true,
        false,
        Arc::new(|_ctx, _args| Ok(ToolCallResult::json(&json!({ "healthy": true })))),
    );

    // Now 26 tools offered
    assert_eq!(registry.offered_tools(false).len(), 26);
    assert!(registry
        .offered_tools(false)
        .iter()
        .any(|t| t.name == "dwebenv.health_summary"));

    // Call the guest tool
    let res = registry
        .call_tool("dwebenv.health_summary", &ctx, &json!({}))
        .await
        .expect("Guest tool call should succeed");
    assert!(!res.is_error);
    assert!(res.content[0].text.contains("\"healthy\":true"));

    // Emit PluginChanged event for "dwebenv"
    let event = PluginChanged {
        plugin_id: "dwebenv".to_string(),
        action: "disabled".to_string(),
    };
    server.handle_plugin_changed(&event);

    // Guest tool should be removed, back to 25 core tools
    assert_eq!(registry.offered_tools(false).len(), 25);
    assert!(!registry
        .offered_tools(false)
        .iter()
        .any(|t| t.name == "dwebenv.health_summary"));

    // Register another guest tool
    registry.register_guest_tool(
        "sample-pkg",
        "sample.tool",
        "Sample tool",
        json!({ "type": "object", "properties": {} }),
        true,
        false,
        Arc::new(|_ctx, _args| Ok(ToolCallResult::text("hello"))),
    );
    assert_eq!(registry.offered_tools(false).len(), 26);

    // Invalidate sessions drops all guest tools
    server.invalidate_sessions();
    assert_eq!(registry.offered_tools(false).len(), 25);
}
