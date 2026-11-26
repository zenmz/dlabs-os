#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::fs;

use dlabs_mcp::register_all_core_tools;
use dlabs_mcp::ToolRegistry;
use serde_json::Value;

#[test]
fn test_25_core_tools_schema_parity() {
    let fixture_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/core_25_tools_snapshot.json"
    );
    let fixture_content =
        fs::read_to_string(fixture_path).expect("Failed to read core_25_tools_snapshot.json");
    let expected_tools: HashMap<String, Value> =
        serde_json::from_str(&fixture_content).expect("Failed to parse fixture JSON");

    assert_eq!(
        expected_tools.len(),
        25,
        "Snapshot fixture should have exactly 25 core tools"
    );

    let registry = ToolRegistry::new();
    register_all_core_tools(&registry);

    let offered = registry.offered_tools(&dlabs_mcp::McpToggles::default(), false);
    assert_eq!(
        offered.len(),
        27,
        "Tool registry should offer exactly 27 core tools (25 + dsystem.list_items/uninstall)"
    );

    for (tool_name, expected) in expected_tools.iter() {
        let actual_tool = registry
            .get_tool(tool_name)
            .unwrap_or_else(|| panic!("Tool '{}' not found in registry", tool_name));

        // 1. Check name
        assert_eq!(actual_tool.name(), tool_name);

        // 2. Check description
        let expected_desc = expected["description"].as_str().unwrap();
        assert_eq!(
            actual_tool.description(),
            expected_desc,
            "Description mismatch for tool '{}'",
            tool_name
        );

        // 3. Check read_only
        let expected_ro = expected["read_only"].as_bool().unwrap();
        assert_eq!(
            actual_tool.is_read_only(),
            expected_ro,
            "read_only mismatch for tool '{}'",
            tool_name
        );

        // 4. Check allowed_with_peer_data
        let expected_ap = expected["allowed_with_peer_data"].as_bool().unwrap();
        assert_eq!(
            actual_tool.is_allowed_with_peer_data(),
            expected_ap,
            "allowed_with_peer_data mismatch for tool '{}'",
            tool_name
        );

        // 5. Check input schema properties and required
        let actual_schema = actual_tool.input_schema();
        let expected_schema = &expected["inputSchema"];

        assert_eq!(
            actual_schema.get("type").and_then(|v| v.as_str()),
            Some("object"),
            "Schema type should be object for tool '{}'",
            tool_name
        );

        let actual_props = actual_schema.get("properties").and_then(|v| v.as_object());
        let expected_props = expected_schema.get("properties");

        if let Some(expected_map) = expected_props.and_then(|v| v.as_object()) {
            let actual_map = actual_props.expect("actual properties should be an object");
            assert_eq!(
                actual_map.len(),
                expected_map.len(),
                "Properties count mismatch for tool '{}'",
                tool_name
            );

            for (prop_name, exp_prop) in expected_map.iter() {
                let act_prop = actual_map.get(prop_name).unwrap_or_else(|| {
                    panic!(
                        "Property '{}' missing in tool '{}'",
                        prop_name, tool_name
                    )
                });

                assert_eq!(
                    act_prop.get("type"),
                    exp_prop.get("type"),
                    "Property '{}' type mismatch in tool '{}'",
                    prop_name,
                    tool_name
                );

                assert_eq!(
                    act_prop.get("description"),
                    exp_prop.get("description"),
                    "Property '{}' description mismatch in tool '{}'",
                    prop_name,
                    tool_name
                );
            }
        }

        // Compare required fields if any
        let actual_req = actual_schema.get("required").and_then(|v| v.as_array());
        let expected_req = expected_schema.get("required").and_then(|v| v.as_array());
        assert_eq!(
            actual_req, expected_req,
            "Required fields mismatch for tool '{}'",
            tool_name
        );
    }
}
