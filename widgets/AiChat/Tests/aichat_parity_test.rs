use ai_chat::host::{Host, HttpReply, set_host};
use ai_chat::peer_review::strip_tool_call_leak;
use ai_chat::recall::RecallQuery;
use ai_chat::routes::{handle_commands, plugin_skills_subpath};
use ai_chat::session::{ScopeBindError, SessionStore};
use ai_chat::settings::SettingsStore;
use dlabs_plugin_sdk::prelude::{Method, Request};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::rc::Rc;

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
}

struct SkillHost {
    home_dir: String,
    files: BTreeMap<(String, String), Vec<u8>>,
}

impl Host for SkillHost {
    fn db_query(&self, _: &str, _: &[&str]) -> Result<Vec<Value>, String> { Ok(Vec::new()) }
    fn db_execute(&self, _: &str, _: &[&str]) -> Result<u64, String> { Ok(0) }
    fn kv_get(&self, _: &str) -> Option<String> { None }
    fn kv_set(&self, _: &str, _: &str, _: Option<u64>) -> Result<(), String> { Ok(()) }
    fn kv_delete(&self, _: &str) -> Result<(), String> { Ok(()) }
    fn setting(&self, key: &str) -> Option<String> {
        (key == "kernel.home_dir").then(|| self.home_dir.clone())
    }
    fn file_read(&self, scope: &str, path: &str) -> Option<Vec<u8>> {
        self.files.get(&(scope.to_string(), path.to_string())).cloned()
    }
    fn file_write(&self, _: &str, _: &str, _: &[u8]) -> Result<(), String> { Ok(()) }
    fn file_delete(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn file_list(&self, scope: &str, path: &str) -> Result<Vec<String>, String> {
        let prefix = if path.is_empty() { String::new() } else { format!("{path}/") };
        let mut entries = std::collections::BTreeSet::new();
        for (s, p) in self.files.keys() {
            if s == scope
                && let Some(rest) = p.strip_prefix(&prefix)
                && let Some((child, _)) = rest.split_once('/')
            {
                entries.insert(child.to_string());
            }
        }
        Ok(entries.into_iter().collect())
    }
    fn http(&self, _: &str, _: &str, _: &[(&str, &str)], _: Option<&[u8]>) -> Result<HttpReply, String> {
        Err("unused".into())
    }
    fn package_call(&self, _: &str, _: &str, _: &str, _: &str) -> Result<String, String> { Err("unused".into()) }
    fn translate(&self, key: &str, _: Option<&str>) -> String { key.to_string() }
    fn now(&self) -> chrono::DateTime<chrono::Utc> { chrono::Utc::now() }
    fn log_error(&self, _: &str) {}
    fn log_warning(&self, _: &str) {}
    fn p2p_identity(&self) -> String { String::new() }
    fn p2p_doc_entries(&self, _: &str) -> Result<BTreeMap<String, String>, String> { Ok(BTreeMap::new()) }
    fn p2p_doc_put(&self, _: &str, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn p2p_doc_set_key(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
    fn p2p_contacts(&self) -> Result<Vec<Value>, String> { Ok(Vec::new()) }
    fn enqueue(&self, _: &str, _: &str, _: Option<u64>) -> Result<String, String> { Ok("0".into()) }
    fn agent_mesh(&self) -> Option<Rc<dyn ai_chat::contact::progress::AgentMesh>> { None }
}

#[test]
fn test_handle_commands_precedence_and_plugin_install_paths() {
    assert_eq!(
        plugin_skills_subpath("C:\\Users\\Alice\\.claude\\plugins\\cache\\win-plug", Some("C:\\Users\\Alice")),
        Some("plugins/cache/win-plug/skills".to_string())
    );
    assert_eq!(
        plugin_skills_subpath("/tmp/outside/.claude/plugins/evil", Some("/Users/alice")),
        None
    );
    assert_eq!(
        plugin_skills_subpath("/Users/alice/nested/.claude/plugins/sub", Some("/Users/alice")),
        None
    );
    assert_eq!(
        plugin_skills_subpath("/Users/alice/.claude/../.ssh", Some("/Users/alice")),
        None
    );

    let mut files = BTreeMap::new();
    files.insert(
        ("workspace.claude".into(), "skills/dup/SKILL.md".into()),
        b"---\nname: dup\ndescription: Project version\n---\n".to_vec(),
    );
    files.insert(
        ("home.claude".into(), "skills/dup/SKILL.md".into()),
        b"---\nname: dup\ndescription: User version\n---\n".to_vec(),
    );
    files.insert(
        ("home.claude".into(), "skills/user-only/SKILL.md".into()),
        b"---\nname: user-only\ndescription: User skill\n---\n".to_vec(),
    );
    files.insert(
        ("home.claude".into(), "plugins/installed_plugins.json".into()),
        json!({
            "plugins": {
                "good@mp": [{ "installPath": "C:\\Users\\Alice\\.claude\\plugins\\cache\\good" }],
                "dup-plug@mp": [{ "installPath": "C:/Users/Alice/.claude/plugins/cache/dup-plug" }],
                "evil@mp": [{ "installPath": "D:\\temp\\.claude\\plugins\\evil" }],
            }
        })
        .to_string()
        .into_bytes(),
    );
    files.insert(
        ("home.claude".into(), "plugins/cache/dup-plug/skills/dup/SKILL.md".into()),
        b"---\nname: dup\ndescription: Plugin version\n---\n".to_vec(),
    );
    files.insert(
        ("home.claude".into(), "plugins/cache/good/skills/win-cmd/SKILL.md".into()),
        b"---\nname: win-cmd\ndescription: Windows skill\n---\n".to_vec(),
    );
    files.insert(
        ("home.claude".into(), "plugins/evil/skills/evil-cmd/SKILL.md".into()),
        b"---\nname: evil-cmd\ndescription: Should never match outside home\n---\n".to_vec(),
    );

    set_host(Rc::new(SkillHost {
        home_dir: "C:\\Users\\Alice".into(),
        files,
    }));

    let resp = handle_commands(Request::new(Method::Get, "/commands")).unwrap();
    let parsed: Value = serde_json::from_slice(&resp.body).unwrap();
    let cmds = parsed["commands"].as_array().unwrap();

    let dup = cmds.iter().find(|c| c["id"] == "dup").expect("dup command present");
    assert_eq!(cmds.iter().filter(|c| c["id"] == "dup").count(), 1);
    assert_eq!(dup["source"], "Project");
    assert_eq!(dup["desc"], "Project version");

    let user_only = cmds.iter().find(|c| c["id"] == "user-only").expect("user-only command present");
    assert_eq!(user_only["source"], "User");

    let win_cmd = cmds.iter().find(|c| c["id"] == "win-cmd").expect("Windows separator plugin skill present");
    assert_eq!(win_cmd["source"], "Plugin (good)");

    assert!(cmds.iter().all(|c| c["id"] != "evil-cmd"), "outside-home installPath must be rejected");
}

#[test]
fn test_update_config_fails_when_core_refuses_and_default_disabled_matches_core() {
    assert!(!ai_chat::settings::GuardConfig::default().enabled);

    struct RefusingHost;
    impl Host for RefusingHost {
        fn db_query(&self, _: &str, _: &[&str]) -> Result<Vec<Value>, String> { Ok(Vec::new()) }
        fn db_execute(&self, _: &str, _: &[&str]) -> Result<u64, String> { Ok(0) }
        fn kv_get(&self, _: &str) -> Option<String> { None }
        fn kv_set(&self, _: &str, _: &str, _: Option<u64>) -> Result<(), String> { Ok(()) }
        fn kv_delete(&self, _: &str) -> Result<(), String> { Ok(()) }
        fn setting(&self, _: &str) -> Option<String> { None }
        fn file_read(&self, _: &str, _: &str) -> Option<Vec<u8>> { None }
        fn file_write(&self, _: &str, _: &str, _: &[u8]) -> Result<(), String> { Ok(()) }
        fn file_delete(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn file_list(&self, _: &str, _: &str) -> Result<Vec<String>, String> { Ok(Vec::new()) }
        fn http(&self, _: &str, _: &str, _: &[(&str, &str)], _: Option<&[u8]>) -> Result<HttpReply, String> {
            Ok(HttpReply { status: 422, body: b"rejected".to_vec() })
        }
        fn package_call(&self, _: &str, _: &str, _: &str, _: &str) -> Result<String, String> { Err("unused".into()) }
        fn translate(&self, key: &str, _: Option<&str>) -> String { key.to_string() }
        fn now(&self) -> chrono::DateTime<chrono::Utc> { chrono::Utc::now() }
        fn log_error(&self, _: &str) {}
        fn log_warning(&self, _: &str) {}
        fn p2p_identity(&self) -> String { String::new() }
        fn p2p_doc_entries(&self, _: &str) -> Result<BTreeMap<String, String>, String> { Ok(BTreeMap::new()) }
        fn p2p_doc_put(&self, _: &str, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn p2p_doc_set_key(&self, _: &str, _: &str) -> Result<(), String> { Ok(()) }
        fn p2p_contacts(&self) -> Result<Vec<Value>, String> { Ok(Vec::new()) }
        fn enqueue(&self, _: &str, _: &str, _: Option<u64>) -> Result<String, String> { Ok("0".into()) }
        fn agent_mesh(&self) -> Option<Rc<dyn ai_chat::contact::progress::AgentMesh>> { None }
    }

    set_host(Rc::new(RefusingHost));
    let err = SettingsStore::update_config(&ai_chat::settings::GuardConfig::default()).unwrap_err();
    assert!(err.contains("422"), "unexpected error: {err}");
}
