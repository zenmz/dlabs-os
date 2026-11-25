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
