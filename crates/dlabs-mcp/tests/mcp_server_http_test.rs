#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::net::SocketAddr;
use std::sync::Arc;

use dlabs_mcp::{
    register_all_core_tools, router, AuthConfig, McpServer, ToolContext, ToolRegistry,
};
use reqwest::header::HeaderMap;
use serde_json::{json, Value};
use tokio::net::TcpListener;

async fn spawn_test_server(token: Option<&str>) -> (SocketAddr, ToolContext) {
    let registry = Arc::new(ToolRegistry::new());
    register_all_core_tools(&registry);

    let ctx = ToolContext::new();
    let server = Arc::new(McpServer::new(registry, ctx.clone()));

    let auth_config = AuthConfig::new(token.map(|s| s.to_string()));
    let app = router(server, auth_config);

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("Failed to bind ephemeral test port");
    let addr = listener.local_addr().expect("Failed to get local addr");

    tokio::spawn(async move {
        axum::serve(listener, app)
            .await
            .expect("Server failed to run");
    });

    (addr, ctx)
}

#[tokio::test]
async fn test_http_auth_unauthorized_and_authorized() {
    let (addr, _ctx) = spawn_test_server(Some("secret-mcp-token-123")).await;
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/mcp/dlabs");

    // 1. Missing Authorization header -> 401
    let resp = client
        .post(&url)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ping"
        }))
        .send()
        .await
        .expect("Request failed");

    assert_eq!(resp.status(), 401);
    let body: Value = resp.json().await.expect("Failed to parse JSON body");
    assert_eq!(body["error"], "Unauthorized");

    // 2. Invalid Bearer token -> 401
    let resp = client
        .post(&url)
        .header("Authorization", "Bearer wrong-token")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ping"
        }))
        .send()
        .await
        .expect("Request failed");

    assert_eq!(resp.status(), 401);
    let body: Value = resp.json().await.expect("Failed to parse JSON body");
    assert_eq!(body["error"], "Unauthorized");

    // 3. Valid Bearer token -> 200
    let resp = client
        .post(&url)
        .header("Authorization", "Bearer secret-mcp-token-123")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "ping"
        }))
        .send()
        .await
        .expect("Request failed");

    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.expect("Failed to parse JSON body");
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(body["id"], 1);
    assert_eq!(body["result"], json!({}));
}

#[tokio::test]
async fn test_http_mcp_lifecycle() {
    let (addr, _ctx) = spawn_test_server(Some("test-token")).await;
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/mcp/dlabs");

    let mut auth_headers = HeaderMap::new();
    auth_headers.insert("Authorization", "Bearer test-token".parse().unwrap());

    // 1. Initialize
    let init_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "AI Assistant Client", "version": "1.0.0" }
            }
        }))
        .send()
        .await
        .expect("Failed to send initialize")
        .json()
        .await
        .expect("Failed to parse JSON");

    assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "DLabsOS");
    assert_eq!(init_resp["result"]["serverInfo"]["version"], "1.0.0");
    assert!(init_resp["result"]["instructions"].as_str().unwrap().contains("DLabsOS personal assistant"));

    // 2. notifications/initialized -> 204 No Content
    let notif_resp = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .send()
        .await
        .expect("Failed to send notification");
    assert_eq!(notif_resp.status(), 204);

    // 3. tools/list -> 200, 25 tools
    let list_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .send()
        .await
        .expect("Failed to send tools/list")
        .json()
        .await
        .expect("Failed to parse JSON");

    let tools = list_resp["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 25);

    // 4. tools/call -> desktop.set_theme
    let set_theme_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "desktop.set_theme",
                "arguments": { "theme": "light" }
            }
        }))
        .send()
        .await
        .expect("Failed to send tools/call")
        .json()
        .await
        .expect("Failed to parse JSON");

    assert_eq!(set_theme_resp["result"]["isError"], false);
    assert!(set_theme_resp["result"]["content"][0]["text"].as_str().unwrap().contains("\"theme\":\"light\""));

    // 5. tools/call -> desktop.get_preferences reflects the updated theme
    let get_pref_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "desktop.get_preferences",
                "arguments": {}
            }
        }))
        .send()
        .await
        .expect("Failed to send tools/call")
        .json()
        .await
        .expect("Failed to parse JSON");

    assert_eq!(get_pref_resp["result"]["isError"], false);
    assert!(get_pref_resp["result"]["content"][0]["text"].as_str().unwrap().contains("\"theme\":\"light\""));

    // 6. tools/call -> non-existent tool -> error code -32602
    let unknown_tool_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "unknown_tool",
                "arguments": {}
            }
        }))
        .send()
        .await
        .expect("Failed to send tools/call")
        .json()
        .await
        .expect("Failed to parse JSON");

    assert_eq!(unknown_tool_resp["error"]["code"], -32602);
    assert!(unknown_tool_resp["error"]["message"].as_str().unwrap().contains("Tool [unknown_tool] not found."));

    // 7. tools/call with x-peer-data-tainted header -> desktop.set_theme rejected
    let tainted_resp: Value = client
        .post(&url)
        .headers(auth_headers.clone())
        .header("x-peer-data-tainted", "true")
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "desktop.set_theme",
                "arguments": { "theme": "dark" }
            }
        }))
        .send()
        .await
        .expect("Failed to send tools/call")
        .json()
        .await
        .expect("Failed to parse JSON");

    assert_eq!(tainted_resp["result"]["isError"], true);
    assert!(tainted_resp["result"]["content"][0]["text"].as_str().unwrap().contains("data from other people"));
}
