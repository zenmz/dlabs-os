#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::Arc;

use dlabs_agent::driver::mock::MockDriver;
use dlabs_agent::manager::AgentManager;
use dlabs_agent::types::McpServerConfig;

const DLABS: &str = "http://127.0.0.1:5758/mcp/dlabs";

fn server(url: &str) -> McpServerConfig {
    serde_json::from_value(serde_json::json!({
        "type": "http",
        "url": url,
        "headers": { "X-AiChat-Session": "chat-1" }
    }))
    .unwrap()
}

#[test]
fn only_the_core_dlabs_endpoint_gets_the_token() {
    let manager = AgentManager::new(Arc::new(MockDriver::new())).with_dlabs_mcp(DLABS, Some("secret".into()));
    let mut servers = HashMap::from([
        ("dlabs".to_string(), server(DLABS)),
        ("other".to_string(), server("https://mcp.example.test/mcp")),
    ]);
    manager.authorize_mcp(&mut servers);

    let dlabs = servers["dlabs"].headers.as_ref().unwrap();
    assert_eq!(dlabs["Authorization"], "Bearer secret");
    assert_eq!(dlabs["X-AiChat-Session"], "chat-1");
    assert!(!servers["other"].headers.as_ref().unwrap().contains_key("Authorization"));
}

#[test]
fn no_token_leaves_servers_unchanged() {
    let manager = AgentManager::new(Arc::new(MockDriver::new())).with_dlabs_mcp(DLABS, None);
    let mut servers = HashMap::from([("dlabs".to_string(), server(DLABS))]);
    manager.authorize_mcp(&mut servers);
    assert!(!servers["dlabs"].headers.as_ref().unwrap().contains_key("Authorization"));
}
