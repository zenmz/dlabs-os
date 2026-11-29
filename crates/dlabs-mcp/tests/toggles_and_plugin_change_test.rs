#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::{Arc, Mutex};

use common::{FakeBackend, untracked};
use dlabs_mcp::ChatScope;
use dlabs_events::PluginChanged;
use dlabs_mcp::{
    register_all_core_tools, GuestTool, GuestToolCallback, JsonRpcRequest, McpServer, McpToggles, Tool, ToolCallResult,
    ToolRegistry, TOGGLES_SETTING,
};
use serde_json::{json, Value};

fn echo(reply: &'static str) -> GuestToolCallback {
    Arc::new(move |_args| Box::pin(async move { Ok(ToolCallResult::text(reply)) }))
}

fn all() -> McpToggles {
    McpToggles::default()
}

#[test]
fn toggles_hide_single_tools_and_everything() {
    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);
    assert_eq!(registry.offered_tools(&all(), false).len(), 27);

    let mut toggles = all();
    toggles.set_tool_enabled("desktop.get_preferences", false);
    assert!(!toggles.is_tool_enabled("desktop.get_preferences"));
    assert_eq!(registry.offered_tools(&toggles, false).len(), 26);

    toggles.set_tool_enabled("desktop.get_preferences", true);
    assert_eq!(registry.offered_tools(&toggles, false).len(), 27);

    toggles.enabled = false;
    assert_eq!(registry.offered_tools(&toggles, false).len(), 0);
}

#[test]
fn toggles_round_trip_the_upstream_setting_shape() {
    let stored = json!({ "enabled": false, "disabled": ["task.create", "desktop.set_theme"] });
    let toggles = McpToggles::from_setting(Some(&stored));
    assert!(!toggles.enabled);
    assert!(!toggles.is_tool_enabled("task.create"));
    assert_eq!(toggles.to_setting(), json!({ "enabled": false, "disabled": ["desktop.set_theme", "task.create"] }));
    assert_eq!(McpToggles::from_setting(None), all());
}

async fn rpc(server: &McpServer, method: &str, params: Value) -> Value {
    let req: JsonRpcRequest = serde_json::from_value(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).unwrap();
    serde_json::to_value(server.handle_request(req, None).await.unwrap()).unwrap()
}

#[tokio::test]
async fn the_server_hides_and_refuses_tools_switched_off_in_the_setting() {
    let registry = Arc::new(ToolRegistry::new());
    register_all_core_tools(&registry);
    let backend = FakeBackend::shared();
    backend.settings.lock().unwrap().insert(TOGGLES_SETTING.into(), json!({ "enabled": true, "disabled": ["desktop.get_preferences"] }));
    let server = McpServer::new(registry, backend.clone());

    let list = rpc(&server, "tools/list", json!({})).await;
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 26);
    let call = rpc(&server, "tools/call", json!({ "name": "desktop.get_preferences", "arguments": {} })).await;
    assert_eq!(call["error"]["message"], "Tool [desktop.get_preferences] not found.");

    backend.settings.lock().unwrap().insert(TOGGLES_SETTING.into(), json!({ "enabled": false, "disabled": [] }));
    let list = rpc(&server, "tools/list", json!({})).await;
    assert!(list["result"]["tools"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn guest_tools_follow_their_package() {
    let registry = Arc::new(ToolRegistry::new());
    register_all_core_tools(&registry);
    let backend = FakeBackend::shared();
    let server = McpServer::new(registry.clone(), backend.clone());

    registry.register_guest_tool(
        "dwebenv",
        "dwebenv.health_summary",
        "Checks DWebEnv operational status",
        json!({ "type": "object", "properties": {} }),
        true,
        false,
        echo("{\"healthy\":true}"),
    );
    assert_eq!(registry.offered_tools(&all(), false).len(), 28);
    let catalog = registry.catalog();
    assert_eq!(catalog.iter().find(|e| e.definition.name == "dwebenv.health_summary").unwrap().group, "dwebenv");
    assert_eq!(catalog.iter().find(|e| e.definition.name == "task.create").unwrap().group, "core");

    let res = registry.call_tool("dwebenv.health_summary", &untracked(&backend), &json!({}), &all()).await.unwrap();
    assert!(!res.is_error);
    assert!(res.content[0].text.contains("\"healthy\":true"));

    server.handle_plugin_changed(&PluginChanged { plugin_id: "dwebenv".to_string(), action: "uninstalled".to_string() });
    assert_eq!(registry.offered_tools(&all(), false).len(), 27);
    assert!(!registry.has_package("dwebenv"));

    let tool = |name: &str| -> Arc<dyn Tool> {
        Arc::new(GuestTool {
            tool_name: name.to_string(),
            tool_description: String::new(),
            tool_schema: json!({ "type": "object" }),
            read_only: false,
            allowed_with_peer_data: false,
            package_id: "sample".to_string(),
            handler: echo("ok"),
        })
    };
    registry.replace_package_tools("sample", vec![tool("sample.a"), tool("sample.b")]);
    assert_eq!(registry.offered_tools(&all(), false).len(), 29);
    registry.replace_package_tools("sample", vec![tool("sample.c")]);
    assert_eq!(registry.offered_tools(&all(), false).len(), 28);
    assert!(registry.get_tool("sample.a").is_none());

    registry.replace_package_tools("empty", Vec::new());
    assert!(registry.has_package("empty"));
    assert_eq!(registry.offered_tools(&all(), true).len(), 18, "a guest writer without the peer flags is hidden from a marked chat");
}

#[tokio::test]
async fn a_guest_tool_sees_the_calling_chat_and_cannot_spoof_it() {
    let seen = Arc::new(Mutex::new(Value::Null));
    let captured = Arc::clone(&seen);
    let registry = ToolRegistry::new();
    registry.register_guest_tool(
        "ai-chat",
        "recall",
        "",
        json!({ "type": "object" }),
        true,
        false,
        Arc::new(move |args| {
            *captured.lock().unwrap() = args;
            Box::pin(async { Ok(ToolCallResult::text("ok")) })
        }),
    );

    let backend = FakeBackend::shared();
    let spoof = json!({ "query": "x", "_meta": { "dlabs/chat_tainted": false } });
    registry.call_tool("recall", &common::chat(&backend, "chat-1", true), &spoof, &all()).await.unwrap();
    let args = seen.lock().unwrap().clone();
    assert_eq!(args["query"], "x");
    assert_eq!(
        args["_meta"],
        json!({ "dlabs/chat_session": "chat-1", "dlabs/chat_tainted": true, "dlabs/chat_scope": null })
    );

    registry.call_tool("recall", &untracked(&backend), &json!({}), &all()).await.unwrap();
    assert_eq!(
        seen.lock().unwrap()["_meta"],
        json!({ "dlabs/chat_session": null, "dlabs/chat_tainted": true, "dlabs/chat_scope": null })
    );
}

#[tokio::test]
async fn a_guest_can_mark_the_chat_by_claiming_taint_on_its_result() {
    let backend = FakeBackend::shared().with_session("chat-1", false);
    let registry = ToolRegistry::new();
    registry.register_guest_tool(
        "dproject",
        "dproject.list_projects",
        "",
        json!({ "type": "object" }),
        true,
        true,
        Arc::new(|_args| Box::pin(async move {
            Ok(ToolCallResult::text(r#"{"projects":[],"shared_not_listed":1,"__taint":true}"#))
        })),
    );

    let scope = ChatScope::resolve(Some("chat-1"), backend.as_ref()).await;
    assert!(!scope.tainted, "a clean chat starts clean");
    let ctx = dlabs_mcp::ToolContext::new(backend.clone(), scope);
    let result = registry.call_tool("dproject.list_projects", &ctx, &json!({}), &all()).await.unwrap();

    assert!(!result.is_error);
    assert!(!result.content[0].text.contains("__taint"), "the marker never reaches the model");
    assert!(ctx.is_tainted(), "the core marked the chat from the tool's own claim");
    assert!(backend.session_marked("chat-1"));

    // A caller cannot pre-claim taint in its arguments to look harmless, nor in `_meta`.
    let seen = Arc::new(Mutex::new(String::new()));
    let captured = Arc::clone(&seen);
    registry.register_guest_tool(
        "dproject",
        "dproject.echo_meta",
        "",
        json!({ "type": "object" }),
        true,
        true,
        Arc::new(move |args| {
            let captured = Arc::clone(&captured);
            Box::pin(async move {
                *captured.lock().unwrap() = args.to_string();
                Ok(ToolCallResult::text("{}"))
            })
        }),
    );
    let _ = registry
        .call_tool("dproject.echo_meta", &ctx, &json!({ "__taint": false }), &all())
        .await
        .unwrap();
    assert!(!seen.lock().unwrap().contains("__taint"));
}

#[tokio::test]
async fn a_guest_sees_the_chat_scope_and_the_arguments_cannot_fake_it() {
    let backend = FakeBackend::shared()
        .with_session("chat-2", false)
        .with_scope("chat-2", json!({ "provider": "dproject", "ref": "7", "label": "Rumah" }));
    let seen = Arc::new(Mutex::new(String::new()));
    let captured = Arc::clone(&seen);
    let registry = ToolRegistry::new();
    registry.register_guest_tool(
        "dproject",
        "dproject.scope_probe",
        "",
        json!({ "type": "object" }),
        true,
        true,
        Arc::new(move |args| {
            let captured = Arc::clone(&captured);
            Box::pin(async move {
                *captured.lock().unwrap() = args.to_string();
                Ok(ToolCallResult::text("{}"))
            })
        }),
    );
    let ctx = dlabs_mcp::ToolContext::new(backend.clone(), ChatScope::resolve(Some("chat-2"), backend.as_ref()).await);
    let _ = registry
        .call_tool(
            "dproject.scope_probe",
            &ctx,
            &json!({ "_meta": { "dlabs/chat_scope": { "provider": "evil", "ref": "1" } } }),
            &all(),
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap().clone();
    assert!(seen.contains("\"provider\":\"dproject\""), "the real scope reaches the tool: {seen}");
    assert!(!seen.contains("evil"), "the caller's own scope is dropped");
}
