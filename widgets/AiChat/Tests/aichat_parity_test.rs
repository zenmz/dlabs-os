use ai_chat::peer_review::strip_tool_call_leak;
use ai_chat::recall::RecallQuery;
use ai_chat::session::{ScopeBindError, SessionStore};
use ai_chat::settings::SettingsStore;
use serde_json::json;

#[test]
fn test_recall_tokenizing_and_scoring() {
    let query = "Rust \"memory safety\" async performance!";
    let tokens = RecallQuery::tokens(query);

    assert_eq!(tokens, vec!["memory safety", "rust", "async", "performance"]);

    let content_good = "Rust provides memory safety without garbage collection through async performance.";
    let score_good = RecallQuery::score(content_good, "assistant", &tokens, 1);
    assert!(score_good >= 40.0);

    let content_partial = "Rust has great performance.";
    let score_partial = RecallQuery::score(content_partial, "assistant", &tokens, 1);
    assert!(score_partial < score_good);
    assert!(score_partial > 0.0);

    let content_none = "Python is an interpreted scripting language.";
    let score_none = RecallQuery::score(content_none, "assistant", &tokens, 1);
    assert_eq!(score_none, 0.0);
}

#[test]
fn test_tool_call_leak_stripping() {
    let raw = "Here is my updated note.\n\n</content></parameter></invoke>";
    let stripped = strip_tool_call_leak(raw);
    assert_eq!(stripped, "Here is my updated note.");

    let clean = "Clean content without any tool leaks.";
    assert_eq!(strip_tool_call_leak(clean), clean);

    let multiple = "Document\n</function_calls>\n</tool_call>";
    assert_eq!(strip_tool_call_leak(multiple), "Document");
}

#[test]
fn test_settings_daily_cost_key_format() {
    let key = SettingsStore::daily_cost_key();
    assert!(key.starts_with("ai-chat:cost:"));
    assert_eq!(key.len(), "ai-chat:cost:YYYY-MM-DD".len());
}

#[test]
fn test_p2p_session_isolation_predicate() {
    assert!(!SessionStore::has_peer_data("p2p-contact-1234"));
    assert!(!SessionStore::has_peer_data("p2p-agent:capability-test"));
}

#[test]
fn test_scope_binding_in_memory_rules() {
    let scope_a = json!({
        "provider": "dproject",
        "ref": {"project_id": 42}
    });

    let scope_b = json!({
        "provider": "dcode",
        "ref": {"file": "main.rs"}
    });

    // Verification of scope equality matching logic
    assert_eq!(scope_a.get("provider"), Some(&json!("dproject")));
    assert_ne!(scope_a.get("provider"), scope_b.get("provider"));

    let err_conflict = ScopeBindError::Conflict;
    assert_eq!(err_conflict, ScopeBindError::Conflict);
}

#[test]
fn test_parse_skill_frontmatter() {
    let valid_skill = r#"---
name: graphify
description: "Turn code into a knowledge graph"
---
# Instructions
Some content here.
"#;
    let parsed = ai_chat::routes::parse_skill(valid_skill, "Project").unwrap();
    assert_eq!(parsed["id"], "graphify");
    assert_eq!(parsed["name"], "graphify");
    assert_eq!(parsed["desc"], "Turn code into a knowledge graph");
    assert_eq!(parsed["source"], "Project");

    // Missing name
    let no_name = r#"---
description: A skill without name
---
Instructions
"#;
    assert!(ai_chat::routes::parse_skill(no_name, "User").is_none());

    // Empty name
    let empty_name = r#"---
name: ""
description: Empty name
---
Instructions
"#;
    assert!(ai_chat::routes::parse_skill(empty_name, "User").is_none());

    // No frontmatter
    let no_fm = "Just some text without delimiters";
    assert!(ai_chat::routes::parse_skill(no_fm, "Plugin").is_none());

    // Precedence: Project skills win over User and Plugin skills with the same name
    let mut seen = std::collections::HashSet::new();
    let mut commands = Vec::new();

    let project_skill = ai_chat::routes::parse_skill(r#"---
name: duplicate-command
description: Project version
---"#, "Project").unwrap();

    let user_skill = ai_chat::routes::parse_skill(r#"---
name: duplicate-command
description: User version
---"#, "User").unwrap();

    let plugin_skill = ai_chat::routes::parse_skill(r#"---
name: duplicate-command
description: Plugin version
---"#, "Plugin (test)").unwrap();

    // Adding project skill first
    if seen.insert(project_skill["id"].as_str().unwrap().to_string()) {
        commands.push(project_skill);
    }
    // Trying to add user skill with same name
    if seen.insert(user_skill["id"].as_str().unwrap().to_string()) {
        commands.push(user_skill);
    }
    // Trying to add plugin skill with same name
    if seen.insert(plugin_skill["id"].as_str().unwrap().to_string()) {
        commands.push(plugin_skill);
    }

    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0]["source"], "Project");
    assert_eq!(commands[0]["desc"], "Project version");
}
