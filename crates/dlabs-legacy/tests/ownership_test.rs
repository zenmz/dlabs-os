#![allow(clippy::unwrap_used)]

use dlabs_legacy::ownership::{ModuleResolution, ModuleState, OwnershipMap, RouteRule};

#[test]
fn test_default_embedded_ownership_map() {
    let map = OwnershipMap::default_embedded();
    let modules = map.modules();

    assert!(modules.contains_key("kernel-shell"));
    assert!(modules.contains_key("kernel-preferences"));
    assert!(modules.contains_key("kernel-lock"));
    assert!(modules.contains_key("kernel-workspace"));
    assert!(modules.contains_key("kernel-packages"));

    // Migrated modules are in Rust state, remaining modules in legacy
    assert_eq!(modules["kernel-shell"].0.state, ModuleState::Rust);
    assert_eq!(modules["kernel-preferences"].0.state, ModuleState::Rust);
    assert_eq!(modules["kernel-lock"].0.state, ModuleState::Rust);
    assert_eq!(modules["kernel-workspace"].0.state, ModuleState::Rust);
    assert_eq!(modules["kernel-packages"].0.state, ModuleState::Rust);
}

#[test]
fn test_route_rule_parsing_and_matching() {
    // Exact method and root path
    let rule = RouteRule::parse("GET /").unwrap();
    assert_eq!(rule.method.as_deref(), Some("GET"));
    assert_eq!(rule.pattern, "/");
    assert!(rule.matches("GET", "/"));
    assert!(rule.matches("GET", "/?foo=bar"));
    assert!(!rule.matches("POST", "/"));
    assert!(!rule.matches("GET", "/other"));

    // Wildcard method with recursive glob
    let rule = RouteRule::parse("* /api/plugins/**").unwrap();
    assert_eq!(rule.method, None);
    assert_eq!(rule.pattern, "/api/plugins/**");
    assert!(rule.matches("GET", "/api/plugins"));
    assert!(rule.matches("POST", "/api/plugins/dnote/pages"));
    assert!(rule.matches("DELETE", "/api/plugins/dcode/sub/path"));
    assert!(!rule.matches("GET", "/api/other"));

    // Single-level wildcard
    let rule = RouteRule::parse("POST /api/lock/*").unwrap();
    assert_eq!(rule.method.as_deref(), Some("POST"));
    assert_eq!(rule.pattern, "/api/lock/*");
    assert!(rule.matches("POST", "/api/lock/unlock"));
    assert!(rule.matches("POST", "/api/lock/pin"));
    assert!(!rule.matches("GET", "/api/lock/unlock"));
    assert!(!rule.matches("POST", "/api/lock/sub/unlock"));

    // Method with exact path
    let rule = RouteRule::parse("PUT /api/window-layout").unwrap();
    assert_eq!(rule.method.as_deref(), Some("PUT"));
    assert!(rule.matches("PUT", "/api/window-layout"));
    assert!(rule.matches("PUT", "/api/window-layout/"));
    assert!(!rule.matches("GET", "/api/window-layout"));
}

#[test]
fn test_ownership_resolution_and_force_legacy() {
    let toml = r#"
[module.window-layout]
routes = ["GET /api/window-layout", "PUT /api/window-layout"]
state = "rust"

[module.dnote]
routes = ["* /api/plugins/dnote/**"]
state = "shadow"
"#;

    let map = OwnershipMap::from_toml_str(toml).unwrap();

    // Standard resolution
    let res = map.resolve("GET", "/api/window-layout", &[]);
    assert_eq!(
        res,
        ModuleResolution {
            module_name: Some("window-layout".to_string()),
            state: ModuleState::Rust,
        }
    );

    let res = map.resolve("POST", "/api/plugins/dnote/pages", &[]);
    assert_eq!(
        res,
        ModuleResolution {
            module_name: Some("dnote".to_string()),
            state: ModuleState::Shadow,
        }
    );

    // Unmatched route defaults to legacy
    let res = map.resolve("GET", "/api/unknown", &[]);
    assert_eq!(
        res,
        ModuleResolution {
            module_name: None,
            state: ModuleState::Legacy,
        }
    );

    // Runtime override via force_legacy forces module back to legacy
    let forced = vec!["window-layout".to_string()];
    let res = map.resolve("GET", "/api/window-layout", &forced);
    assert_eq!(
        res,
        ModuleResolution {
            module_name: Some("window-layout".to_string()),
            state: ModuleState::Legacy,
        }
    );
}

#[test]
fn test_mailbox_ownership_resolution() {
    let toml = r#"
[mailbox]
dchat = "legacy"
dagent = "legacy"
"dagent:task_handover" = "rust"
licensing = "rust"
"#;
    let map = OwnershipMap::from_toml_str(toml).unwrap();

    // Specific kind takes precedence
    assert_eq!(
        map.resolve_mailbox("dagent", "task_handover", &[]),
        ModuleState::Rust
    );
    assert_eq!(
        map.resolve_mailbox("dagent", "query", &[]),
        ModuleState::Legacy
    );
    assert_eq!(map.resolve_mailbox("dagent", "", &[]), ModuleState::Legacy);

    // App-level rule
    assert_eq!(
        map.resolve_mailbox("licensing", "grant", &[]),
        ModuleState::Rust
    );
    assert_eq!(
        map.resolve_mailbox("dchat", "msg", &[]),
        ModuleState::Legacy
    );

    // Unknown defaults to legacy
    assert_eq!(
        map.resolve_mailbox("unknown_app", "unknown_type", &[]),
        ModuleState::Legacy
    );

    // Runtime force_legacy overrides
    let forced = vec!["licensing".to_string()];
    assert_eq!(
        map.resolve_mailbox("licensing", "grant", &forced),
        ModuleState::Legacy
    );

    let forced_specific = vec!["dagent:task_handover".to_string()];
    assert_eq!(
        map.resolve_mailbox("dagent", "task_handover", &forced_specific),
        ModuleState::Legacy
    );
}
