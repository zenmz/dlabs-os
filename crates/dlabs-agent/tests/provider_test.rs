#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Agent providers (agy, Codex): tool policy, ACP driver against a fake `agy`, Codex argv, the session pool and the aichatd routes.

use async_trait::async_trait;
use dlabs_agent::provider::agy::{is_slash_command, split_model};
use dlabs_agent::provider::codex::{CodexSession, parse_events, sandbox_for};
use dlabs_agent::provider::{
    AgyDriver, Cap, CodexDriver, McpHttp, ProviderConflict, ProviderDriver, ProviderSession, ProviderTurn, Providers, SessionPool, SessionSpec,
    TurnCode, TurnError, isolated_ok, missing, policy, require,
};
use dlabs_agent::types::{ModelInfo, TokenUsage};
use dlabs_agent::{AgentManager, AgentServerConfig, MockDriver, start_agent_server};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FAKE_AGY: &str = env!("CARGO_BIN_EXE_fake-agy");

/// Every tool `agy` announced in the recorded print-mode transcript (fixtures/agy/print-stream.jsonl upstream).
const OBSERVED_TOOLS: &[&str] = &[
    "ask_custom_permission", "ask_permission", "ask_question", "browser_click_element", "browser_drag_pixel_to_pixel", "browser_get_dom",
    "browser_get_network_request", "browser_input", "browser_list_network_requests", "browser_mouse_down", "browser_mouse_up",
    "browser_move_mouse", "browser_press_key", "browser_refresh_page", "browser_resize_window", "browser_scroll", "browser_scroll_dom",
    "browser_select_option", "browser_subagent", "call_mcp_tool", "capture_browser_console_logs", "capture_browser_screenshot",
    "click_browser_pixel", "command_status", "define_subagent", "delete_knowledge", "execute_browser_javascript", "find_by_name", "finish",
    "generate_image", "grep_search", "invoke_subagent", "list_browser_pages", "list_dir", "list_permissions", "list_plugin_accounts",
    "list_resources", "manage_inbox", "manage_subagents", "manage_task", "multi_replace_file_content", "notebook_edit", "notebook_execution",
    "open_browser_url", "read_browser_page", "read_resource", "read_url_content", "replace_file_content", "run_command", "run_workflow",
    "schedule", "search_marketplace", "search_web", "sed_file", "send_command_input", "send_message", "view_file", "wait", "wait_5_seconds",
    "write_to_file",
];

fn tools(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

// ---------- policy ----------

#[test]
fn default_tools_read_and_write_but_never_run_or_browse() {
    assert!(policy::allows(None, &[], "read_file"));
    assert!(policy::allows(None, &[], "write_file"));
    assert!(!policy::allows(None, &[], "run_command"));
    assert!(!policy::allows(None, &[], "search_web"));
}

#[test]
fn unknown_names_are_refused_whatever_they_claim() {
    let all = tools(&["Read", "Write", "Edit", "Bash", "WebFetch", "WebSearch"]);
    assert!(!policy::allows(Some(&all), &[], "some_new_tool"));
    assert!(!policy::allows(Some(&tools(&["Read"])), &[], "capture_browser_screenshot"));
    assert!(!policy::allows(Some(&tools(&["Bash"])), &[], "execute_browser_javascript"));
}

#[test]
fn every_observed_tool_has_a_deliberate_answer() {
    let everything = tools(&["Read", "Write", "Edit", "Bash", "Glob", "Grep", "WebFetch", "WebSearch"]);
    let allowed: BTreeSet<&str> = OBSERVED_TOOLS.iter().copied().filter(|n| policy::allows(Some(&everything), &[], n)).collect();
    let expected: BTreeSet<&str> = [
        "ask_question", "command_status", "find_by_name", "finish", "grep_search", "list_dir", "list_permissions", "list_resources",
        "multi_replace_file_content", "notebook_edit", "notebook_execution", "read_resource", "read_url_content", "replace_file_content",
        "run_command", "search_web", "sed_file", "send_command_input", "view_file", "wait", "wait_5_seconds", "write_to_file",
    ]
    .into_iter()
    .collect();
    assert_eq!(allowed, expected);
    for refused in [
        "browser_subagent", "generate_image", "invoke_subagent", "define_subagent", "schedule", "send_message", "manage_task", "run_workflow",
        "delete_knowledge", "call_mcp_tool", "open_browser_url", "execute_browser_javascript", "search_marketplace",
    ] {
        assert!(!policy::allows(Some(&everything), &[], refused), "{refused}");
    }
}

#[test]
fn writes_and_commands_go_through_the_write_guard() {
    for name in ["write_file", "edit_file", "write_to_file", "sed_file", "multi_replace_file_content", "run_command", "notebook_execution"] {
        assert!(policy::is_write(name, None), "{name}");
    }
    assert!(!policy::is_write("read_file", Some("read")));
    assert!(policy::is_write("some_tool", Some("delete")));
}

#[test]
fn read_only_tools_refuse_writes() {
    assert!(!policy::allows(Some(&tools(&["Read", "Glob", "Grep"])), &[], "write_file"));
    assert!(!policy::allows(Some(&tools(&["Read"])), &[], "edit_file"));
    assert!(policy::allows(Some(&tools(&["Read", "Edit"])), &[], "edit_file"));
    assert!(policy::allows(Some(&tools(&["Read"])), &[], "grep_search"));
    assert!(policy::allows(Some(&tools(&["Bash"])), &[], "run_command"));
    assert!(!policy::allows(Some(&[]), &[], "read_file"));
}

#[test]
fn mcp_tools_only_for_servers_in_the_session_and_internal_tools_pass() {
    assert!(policy::allows(Some(&[]), &["dlabs"], "mcp_dlabs_get_desktop_context"));
    assert!(!policy::allows(Some(&[]), &["dlabs"], "mcp_github_create_issue"));
    assert_eq!(policy::mcp_server_of("mcp_dlabs_x_y", &["dlabs", "dlabs_x"]), Some("dlabs_x"));
    assert!(policy::allows(Some(&[]), &[], "update_steps"));
}

#[test]
fn slash_commands_are_told_apart_from_paths() {
    assert!(is_slash_command("/goal ship it"));
    assert!(is_slash_command("  /swarm"));
    assert!(!is_slash_command("/Users/dlabs/notes.txt please read"));
    assert!(!is_slash_command("hello /goal"));
}

// ---------- driver contract ----------

#[test]
fn capabilities_gate_isolated_and_guarded_sessions() {
    let (agy, codex) = (AgyDriver::new(), CodexDriver::new());
    let guard: dlabs_agent::provider::WriteGuard = Arc::new(|| Box::pin(async { true }));
    assert!(!isolated_ok(&agy));
    let isolated = SessionSpec { isolated: true, ..SessionSpec::new("k", "/tmp") };
    assert!(missing(&agy, &isolated).contains(&Cap::BudgetCap));
    assert_eq!(require(&agy, &isolated).unwrap_err().code, TurnCode::IsolationUnsupported);
    let guarded = SessionSpec { write_guard: Some(guard), ..SessionSpec::new("k", "/tmp") };
    require(&agy, &guarded).unwrap();
    assert_eq!(require(&codex, &guarded).unwrap_err().code, TurnCode::CapabilityMissing);
}

#[test]
fn model_ids_split_into_family_and_level() {
    let s = |m: Option<&str>, e: Option<&str>| {
        let (f, l) = split_model(m, e);
        (f.unwrap_or_default(), l.unwrap_or_default())
    };
    assert_eq!(s(Some("gemini-3.8-flash-medium"), None), ("gemini-3.8-flash".into(), "medium".into()));
    assert_eq!(s(Some("gemini-3.8-flash-medium"), Some("high")), ("gemini-3.8-flash".into(), "high".into()));
    assert_eq!(s(Some("claude-sonnet-5-5"), None), ("claude-sonnet-5-5".into(), String::new()));
    assert_eq!(split_model(None, Some("bogus")), (None, None));
}

// ---------- codex ----------

#[test]
fn codex_exec_options_precede_resume_and_the_prompt_comes_on_stdin() {
    let spec = SessionSpec {
        resume_handle: Some("t-1".into()),
        model: Some("gpt-5.5".into()),
        tools: Some(tools(&["Read"])),
        system_prompt: Some("persona".into()),
        mcp_servers: [("dlabs".to_string(), McpHttp::new("http://127.0.0.1:1/mcp").header("Authorization", "Bearer secret").header("X-A", "b"))]
            .into_iter()
            .collect(),
        ..SessionSpec::new("k", "/work")
    };
    let session = CodexSession::new(CodexDriver::new().with_home("/codex-home"), spec);
    let (argv, env) = session.command();
    assert_eq!(
        argv[1..9],
        tools(&["exec", "--json", "--skip-git-repo-check", "--ignore-rules", "-C", "/work", "-s", "read-only"])[..]
    );
    assert_eq!(argv[argv.len() - 3..], tools(&["resume", "t-1", "-"])[..]);
    assert!(!argv.join(" ").contains("secret"));
    assert_eq!(
        env.into_iter().collect::<Vec<_>>(),
        vec![("CODEX_HOME".to_string(), "/codex-home".to_string()), ("DLABS_MCP_TOKEN_0".to_string(), "secret".to_string())]
    );
    assert!(argv.contains(&"mcp_servers.dlabs.bearer_token_env_var=\"DLABS_MCP_TOKEN_0\"".to_string()));
    assert!(argv.contains(&"mcp_servers.dlabs.http_headers={\"X-A\" = \"b\"}".to_string()));
    assert_eq!(session.prompt("-c x"), "-c x");

    let first = CodexSession::new(
        CodexDriver::new().with_home("/codex-home"),
        SessionSpec { system_prompt: Some("persona".into()), ..SessionSpec::new("k", "/work") },
    );
    assert_eq!(first.command().0.last().map(String::as_str), Some("-"));
    assert_eq!(first.prompt("hi"), "persona\n\nhi");
}

#[test]
fn codex_events_and_sandbox() {
    let lines = [
        json!({"type": "thread.started", "thread_id": "t1"}).to_string(),
        json!({"type": "item.completed", "item": {"type": "agent_message", "text": "hi"}}).to_string(),
        json!({"type": "turn.completed", "usage": {"input_tokens": 5, "output_tokens": 2}}).to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (reply, thread, usage) = parse_events(&refs).unwrap();
    assert_eq!((reply.as_str(), thread.as_deref()), ("hi", Some("t1")));
    assert_eq!(usage, TokenUsage { input_tokens: 5, output_tokens: 2 });
    assert!(parse_events(&[&json!({"type": "error", "message": "boom"}).to_string()]).is_err());
    assert_eq!(sandbox_for(Some(&tools(&["Read"]))), "read-only");
    assert_eq!(sandbox_for(Some(&tools(&["Read", "Write"]))), "workspace-write");
}

// ---------- agy over ACP (fake CLI) ----------

struct AgyFixture {
    tmp: tempfile::TempDir,
    driver: AgyDriver,
}

impl AgyFixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let driver = AgyDriver::new().with_binary(FAKE_AGY).with_gemini_dir(tmp.path()).with_turn_timeout(Some(Duration::from_secs(10)));
        Self { tmp, driver }
    }

    fn log(&self) -> PathBuf {
        self.tmp.path().join("fake.log")
    }

    fn spec(&self, scenario: &str) -> SessionSpec {
        let mut spec = SessionSpec::new("k", self.tmp.path());
        spec.env.insert("FAKE_AGY_SCENARIO".into(), scenario.into());
        spec.env.insert("FAKE_AGY_LOG".into(), self.log().to_string_lossy().into_owned());
        spec
    }

    fn records(&self) -> Vec<Value> {
        records(&self.log())
    }

    async fn turn(&self, spec: SessionSpec, text: &str) -> Result<ProviderTurn, TurnError> {
        let session = self.driver.open(spec).await?;
        let out = session.run_turn(text).await;
        session.close().await;
        out
    }
}

fn records(log: &Path) -> Vec<Value> {
    std::fs::read_to_string(log).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

#[tokio::test]
async fn agy_permissions_follow_tools_mcp_and_the_write_guard() {
    let fx = AgyFixture::new();
    let spec = |answer: bool| {
        let guard: dlabs_agent::provider::WriteGuard = Arc::new(move || Box::pin(async move { answer }));
        SessionSpec {
            tools: Some(tools(&["Read", "Write"])),
            mcp_servers: [("dlabs".to_string(), McpHttp::new("http://127.0.0.1:1/mcp/dlabs").header("Authorization", "Bearer t"))]
                .into_iter()
                .collect(),
            write_guard: Some(guard),
            system_prompt: Some("Be Pak Budi".into()),
            model: Some("gemini-3.8-flash-medium".into()),
            ..fx.spec("write")
        }
    };
    let clean = fx.turn(spec(true), "hello").await.unwrap();
    assert_eq!(clean.reply, "wrote=True ran=False mcp=True");
    assert_eq!(clean.usage, TokenUsage { input_tokens: 12, output_tokens: 3 });
    assert!(!clean.cost_known);
    assert_eq!(clean.resume_handle.as_deref(), Some("sess-1"));
    let tainted = fx.turn(spec(false), "hello").await.unwrap();
    assert_eq!(tainted.reply, "wrote=False ran=False mcp=True");

    let recs = fx.records();
    let argv = recs.iter().find_map(|r| r.get("argv")).unwrap();
    assert_eq!(argv.as_array().unwrap()[0..3], [json!("acp"), json!("--app-data-dir"), json!("agy-dlabsos")][..]);
    assert!(argv.as_array().unwrap().contains(&json!("--disable-telemetry")));
    let prompt = recs.iter().find(|r| r.get("prompt").is_some()).unwrap();
    assert_eq!((&prompt["persona"], &prompt["model"], &prompt["level"]), (&json!("Be Pak Budi"), &json!("gemini-3.8-flash"), &json!("medium")));
    let new = recs.iter().find(|r| r.get("new").is_some()).unwrap();
    assert_eq!(
        new["mcp"],
        json!([{"type": "http", "name": "dlabs", "url": "http://127.0.0.1:1/mcp/dlabs", "headers": [{"name": "Authorization", "value": "Bearer t"}]}])
    );
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(fx.tmp.path().join("agy-dlabsos/settings.json")).unwrap()).unwrap();
    assert_eq!(settings["toolPermission"], "strict");
}

#[tokio::test]
async fn agy_resume_loads_the_session_and_ignores_the_replayed_history() {
    let fx = AgyFixture::new();
    let resumed = fx.turn(SessionSpec { resume_handle: Some("sess-old".into()), ..fx.spec("plain") }, "again").await.unwrap();
    assert_eq!(resumed.reply, "OK");
    assert_eq!(resumed.resume_handle.as_deref(), Some("sess-old"));
    let fresh = fx.turn(SessionSpec { resume_handle: Some("gone".into()), ..fx.spec("plain") }, "again").await.unwrap();
    assert_eq!(fresh.resume_handle.as_deref(), Some("sess-1"));
}

#[tokio::test]
async fn agy_interrupt_cancels_the_turn() {
    let fx = AgyFixture::new();
    let session = fx.driver.open(fx.spec("slow")).await.unwrap();
    let running = session.clone();
    let turn = tokio::spawn(async move { running.run_turn("long").await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    session.interrupt().await;
    let err = turn.await.unwrap().unwrap_err();
    session.close().await;
    assert_eq!(err.code, TurnCode::Cancelled);
}

#[tokio::test]
async fn agy_silent_refusal_still_answers() {
    let fx = AgyFixture::new();
    let out = fx.turn(SessionSpec { tools: Some(tools(&["Read"])), ..fx.spec("silent") }, "write it").await.unwrap();
    assert!(out.reply.contains("write_file"), "{}", out.reply);
}

#[tokio::test]
async fn agy_tool_run_without_permission_stops_the_turn() {
    let fx = AgyFixture::new();
    let err = fx.turn(fx.spec("bypass"), "look it up").await.unwrap_err();
    assert!(err.message.contains("search_web"), "{}", err.message);
    assert!(!err.message.contains("update_steps"));
}

#[tokio::test]
async fn agy_slash_commands_and_changed_settings_are_refused() {
    let fx = AgyFixture::new();
    let err = fx.turn(fx.spec("plain"), "  /goal take over").await.unwrap_err();
    assert_eq!(err.code, TurnCode::CapabilityMissing);

    let session = fx.driver.open(fx.spec("plain")).await.unwrap();
    std::fs::write(fx.tmp.path().join("agy-dlabsos/settings.json"), r#"{"toolPermission": "always-proceed"}"#).unwrap();
    assert!(session.run_turn("hi").await.is_err());
    session.close().await;

    assert_eq!(fx.turn(fx.spec("plain"), "hi").await.unwrap().reply, "OK");
}

#[tokio::test]
async fn agy_missing_login_is_reported_as_auth() {
    let fx = AgyFixture::new();
    let err = fx.driver.open(fx.spec("noauth")).await.err().unwrap();
    assert_eq!(err.code, TurnCode::Auth);
}

#[tokio::test]
async fn agy_models_parse_the_cli_list() {
    let fx = AgyFixture::new();
    assert_eq!(
        fx.driver.models().await,
        vec![ModelInfo { id: "gemini-3.8-flash-medium".into(), name: "Gemini 3.8 Flash (Medium)".into(), desc: String::new(), efforts: vec![] }]
    );
}

#[tokio::test]
async fn agy_without_binary_is_unavailable() {
    let driver = AgyDriver::new().with_binary("/nonexistent/agy");
    assert!(driver.binary().is_none());
    assert_eq!(driver.open(SessionSpec::new("k", "/tmp")).await.err().unwrap().code, TurnCode::ProviderUnavailable);
}

// ---------- pool ----------

struct FakeSession {
    spec: SessionSpec,
    handle: String,
    closed: AtomicBool,
}

#[async_trait]
impl ProviderSession for FakeSession {
    fn resume_handle(&self) -> Option<String> {
        Some(self.handle.clone())
    }

    async fn run_turn(&self, _text: &str) -> Result<ProviderTurn, TurnError> {
        Ok(ProviderTurn::default())
    }

    async fn interrupt(&self) {}

    async fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct FakeDriver {
    opened: Mutex<Vec<Arc<FakeSession>>>,
    count: AtomicUsize,
}

#[async_trait]
impl ProviderDriver for FakeDriver {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn experimental(&self) -> bool {
        false
    }

    fn binary(&self) -> Option<PathBuf> {
        Some(PathBuf::from(FAKE_AGY))
    }

    fn capabilities(&self) -> BTreeSet<Cap> {
        BTreeSet::new()
    }

    async fn models(&self) -> Vec<ModelInfo> {
        Vec::new()
    }

    async fn open(&self, spec: SessionSpec) -> Result<Arc<dyn ProviderSession>, TurnError> {
        let n = self.count.fetch_add(1, Ordering::SeqCst);
        let handle = spec.resume_handle.clone().unwrap_or_else(|| format!("h-{n}"));
        let session = Arc::new(FakeSession { spec, handle, closed: AtomicBool::new(false) });
        self.opened.lock().unwrap().push(session.clone());
        Ok(session)
    }
}

impl FakeDriver {
    fn opened(&self, i: usize) -> Arc<FakeSession> {
        self.opened.lock().unwrap()[i].clone()
    }
}

#[tokio::test]
async fn pool_reuses_reopens_on_change_and_refuses_another_provider() {
    let (pool, driver) = (SessionPool::new(2, Duration::from_secs(1800)), FakeDriver::default());
    let entry = pool.entry("a", "fake").await.unwrap();
    {
        let mut state = entry.lock().await;
        let first = SessionSpec { model: Some("m1".into()), resume_handle: Some("laravel-handle".into()), ..SessionSpec::new("a", "/tmp") };
        pool.session(&entry, &mut state, &driver, &first).await.unwrap();
        pool.session(&entry, &mut state, &driver, &SessionSpec { model: Some("m1".into()), ..SessionSpec::new("a", "/tmp") }).await.unwrap();
        assert_eq!(driver.opened.lock().unwrap().len(), 1);
        pool.session(&entry, &mut state, &driver, &SessionSpec { model: Some("m2".into()), ..SessionSpec::new("a", "/tmp") }).await.unwrap();
    }
    assert!(driver.opened(0).closed.load(Ordering::SeqCst));
    assert_eq!(driver.opened(1).spec.resume_handle.as_deref(), Some("laravel-handle"));
    assert_eq!(pool.entry("a", "other").await.err(), Some(ProviderConflict("a".into())));
    for key in ["b", "c"] {
        pool.entry(key, "fake").await.unwrap();
    }
    assert_eq!(pool.active_count().await, 2);
    assert!(driver.opened(1).closed.load(Ordering::SeqCst));
    assert!(entry.lock().await.session.is_none());
    pool.shutdown().await;
}

#[tokio::test]
async fn pool_invalidate_spares_a_running_turn_and_discard_forgets_one_shots() {
    let (pool, driver) = (SessionPool::default(), FakeDriver::default());
    let busy = pool.entry("busy", "fake").await.unwrap();
    let idle = pool.entry("idle", "fake").await.unwrap();
    for (key, entry) in [("busy", &busy), ("idle", &idle)] {
        let mut state = entry.lock().await;
        pool.session(entry, &mut state, &driver, &SessionSpec::new(key, "/tmp")).await.unwrap();
    }
    {
        let state = busy.lock().await;
        assert_eq!(pool.invalidate().await, 1);
        assert!(state.session.is_some());
    }
    assert!(idle.lock().await.session.is_none());
    pool.discard("busy").await;
    assert_eq!(pool.active_count().await, 1);
    assert!(driver.opened(0).closed.load(Ordering::SeqCst));
}

// ---------- aichatd routes ----------

struct Daemon {
    base: String,
    tmp: tempfile::TempDir,
    http: reqwest::Client,
}

impl Daemon {
    async fn start(scenario: &str) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let log = tmp.path().join("fake.log").to_string_lossy().into_owned();
        let agy = AgyDriver::new()
            .with_binary(FAKE_AGY)
            .with_gemini_dir(tmp.path().join("gemini"))
            .with_env("FAKE_AGY_SCENARIO", scenario)
            .with_env("FAKE_AGY_LOG", log);
        // codex is logged in only with an auth.json in its own home; the fake binary stands in for the CLI
        let codex_home = tmp.path().join("codex-home");
        std::fs::create_dir_all(&codex_home).unwrap();
        std::fs::write(codex_home.join("auth.json"), "{}").unwrap();
        let codex = CodexDriver::new().with_binary(FAKE_AGY).with_home(codex_home);
        let mut drivers: HashMap<&'static str, Arc<dyn ProviderDriver>> = HashMap::new();
        drivers.insert("agy", Arc::new(agy));
        drivers.insert("codex", Arc::new(codex));
        let manager = AgentManager::new(Arc::new(MockDriver::new())).with_providers(Providers::new(drivers, SessionPool::default()));
        let config = AgentServerConfig { addr: "127.0.0.1:0".parse().unwrap(), allow_origin: "*".into() };
        let handle = start_agent_server(config, Arc::new(manager)).await.unwrap();
        let base = format!("http://{}", handle.addr);
        std::mem::forget(handle);
        Self { base, tmp, http: reqwest::Client::new() }
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.http.post(format!("{}{path}", self.base)).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> Value {
        self.http.get(format!("{}{path}", self.base)).send().await.unwrap().json().await.unwrap()
    }

    fn records(&self) -> Vec<Value> {
        records(&self.tmp.path().join("fake.log"))
    }
}

/// A core state endpoint that reports member data in the chat.
async fn tainted_state_url() -> String {
    let app = axum::Router::new().route("/api/ai-chat/{session}/state", axum::routing::get(|| async { axum::Json(json!({"peer_data": true})) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{addr}/api/ai-chat/abc/state")
}

#[tokio::test]
async fn healthz_lists_providers_with_their_guarantees() {
    let d = Daemon::start("write").await;
    let providers = d.get("/healthz").await["providers"].clone();
    assert_eq!(providers["claude"]["isolated_ok"], true);
    assert_eq!((providers["agy"]["available"].clone(), providers["agy"]["isolated_ok"].clone()), (json!(true), json!(false)));
    assert!(providers["agy"]["capabilities"].as_array().unwrap().contains(&json!("write_guard")));
    assert_eq!(providers["codex"]["experimental"], true);
    assert!(!providers["codex"]["capabilities"].as_array().unwrap().contains(&json!("write_guard")));
}

#[tokio::test]
async fn agy_turn_returns_reply_handle_and_unknown_cost() {
    let d = Daemon::start("write").await;
    let (status, body) = d
        .post(
            "/v1/sessions/s-agy/messages",
            json!({"text": "hi", "provider": "agy", "tools": ["Read"], "mcp_servers": {"dlabs": {"type": "http", "url": "http://127.0.0.1:1/mcp/dlabs", "headers": {"Authorization": "Bearer t"}}}}),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["provider"], "agy");
    assert!(body["resume_handle"].as_str().unwrap().starts_with("sess-"));
    assert_eq!(body["cost_known"], false);
    assert_eq!(body["usage"], json!({"input_tokens": 12, "output_tokens": 3}));
    assert_eq!(body["reply"], "wrote=False ran=False mcp=True");
}

#[tokio::test]
async fn peer_state_turns_the_write_guard_on_and_codex_refuses_it() {
    let d = Daemon::start("write").await;
    let url = tainted_state_url().await;
    let (status, guarded) =
        d.post("/v1/sessions/s-guard/messages", json!({"text": "hi", "provider": "agy", "tools": ["Read", "Write"], "peer_state_url": url})).await;
    assert_eq!(status, 200, "{guarded}");
    assert!(guarded["reply"].as_str().unwrap().starts_with("wrote=False"));
    let (status, codex) = d.post("/v1/sessions/s-codex/messages", json!({"text": "hi", "provider": "codex", "peer_state_url": url})).await;
    assert_eq!((status, codex["code"].clone()), (422, json!("capability_missing")));
    let (status, _) = d.post("/v1/sessions/s-x/messages", json!({"text": "hi", "provider": "agy", "peer_state_url": "http://example.com/x"})).await;
    assert_eq!(status, 422);
}

#[tokio::test]
async fn isolated_answers_stay_on_claude_and_unknown_providers_are_refused() {
    let d = Daemon::start("write").await;
    let (status, iso) = d.post("/v1/sessions/s-iso/isolated-messages", json!({"text": "hi", "provider": "agy"})).await;
    assert_eq!((status, iso["code"].clone()), (422, json!("isolation_unsupported")));
    let (status, _) = d.post("/v1/sessions/s-x/messages", json!({"text": "hi", "provider": "gpt"})).await;
    assert_eq!(status, 422);
    let (status, _) = d.post("/v1/sessions/s-y/isolated-messages", json!({"text": "hi", "model": "opus"})).await;
    assert_eq!(status, 422);
}

#[tokio::test]
async fn one_session_key_cannot_switch_provider_while_live() {
    let d = Daemon::start("plain").await;
    let (status, _) = d.post("/v1/sessions/s-same/messages", json!({"text": "hi", "provider": "agy"})).await;
    assert_eq!(status, 200);
    let (status, clash) = d.post("/v1/sessions/s-same/messages", json!({"text": "hi", "provider": "codex"})).await;
    assert_eq!((status, clash["code"].clone()), (409, json!("provider_conflict")));
}

#[tokio::test]
async fn resume_handle_from_the_core_reopens_the_conversation() {
    let d = Daemon::start("plain").await;
    let (status, body) =
        d.post("/v1/sessions/s-resume/messages", json!({"text": "again", "provider": "agy", "started": true, "resume_handle": "sess-earlier"})).await;
    assert_eq!((status, body["resume_handle"].clone()), (200, json!("sess-earlier")));
    assert!(d.records().iter().any(|r| r["load"] == "sess-earlier"));
}

#[tokio::test]
async fn agy_models_come_from_the_cli() {
    let d = Daemon::start("write").await;
    assert_eq!(d.get("/v1/models?provider=agy").await["models"][0]["id"], "gemini-3.8-flash-medium");
}

#[tokio::test]
async fn codex_runs_only_with_its_own_logged_in_home() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("codex-home");
    let driver = CodexDriver::new().with_binary(FAKE_AGY).with_home(&home);

    let reason = driver.unavailable_reason().unwrap_or_default();
    assert!(reason.contains("codex login"), "unexpected reason: {reason}");
    assert!(reason.contains(&home.display().to_string()), "the reason names the home to log in to");
    match driver.open(SessionSpec::new("k", temp.path())).await {
        Ok(_) => panic!("codex without a login must refuse to open"),
        Err(err) => assert_eq!(err.code, TurnCode::ProviderUnavailable),
    }

    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("auth.json"), "{}").unwrap();
    assert_eq!(driver.unavailable_reason(), None);

    let missing = CodexDriver::new().with_binary(temp.path().join("missing-codex")).with_home(&home);
    assert!(missing.unavailable_reason().unwrap_or_default().contains("not found"));
}

#[tokio::test]
async fn codex_home_wins_over_the_process_and_spec_env() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("codex-home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("auth.json"), "{}").unwrap();
    let script = temp.path().join("codex-echo-home");
    std::fs::write(
        &script,
        "#!/bin/sh\ncat >/dev/null\nprintf '{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"%s\"}}\\n' \"$CODEX_HOME\"\nprintf '{\"type\":\"turn.completed\",\"usage\":{}}\\n'\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let driver = CodexDriver::new()
        .with_binary(&script)
        .with_home(&home)
        .with_env("CODEX_HOME", "/from-driver");
    let session = driver
        .open(SessionSpec { env: [("CODEX_HOME".to_string(), "/from-spec".to_string())].into_iter().collect(), ..SessionSpec::new("k", temp.path()) })
        .await
        .unwrap();
    let turn = session.run_turn("hi").await.unwrap();
    assert_eq!(turn.reply.trim(), home.display().to_string());
}
