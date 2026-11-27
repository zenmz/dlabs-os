#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use dlabs_plugin_host::permissions::PackagePermissions;
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const AICHAT_WASM: &[u8] = include_bytes!("../../../widgets/AiChat/server/backend.wasm");
const SELF_PEER: &str = "a4000000000000000000000000000000000000000000000000000000000000a4";
const TEAM_MEMBER: &str = "b4000000000000000000000000000000000000000000000000000000000000b4";

#[derive(Default)]
struct TestMeshNode {
    sent: std::sync::Mutex<Vec<(String, String, Value)>>,
}

#[async_trait::async_trait]
impl dlabs_agent_mesh::MeshNode for TestMeshNode {
    fn endpoint_id(&self) -> String {
        SELF_PEER.to_string()
    }

    async fn send(&self, to: &str, _app: &str, msg_type: &str, _id: &str, payload: &Value) -> Result<(), String> {
        self.sent.lock().unwrap().push((to.to_string(), msg_type.to_string(), payload.clone()));
        Ok(())
    }

    async fn contacts(&self) -> Result<Vec<String>, String> {
        Ok(vec![TEAM_MEMBER.to_string()])
    }

    async fn broadcast(&self, _channel: &str, _event: &str, _data: &Value) {}
}

async fn setup_aichat_app() -> (axum::Router, tempfile::TempDir, sqlx::SqlitePool) {
    let (app, temp, pool, _, _) = setup_aichat_app_inner(false, None).await;
    (app, temp, pool)
}

/// The same host with a scripted daemon, so a turn can be polled through running, done or lost.
async fn setup_aichat_app_with_turns(port: u16) -> (axum::Router, tempfile::TempDir, sqlx::SqlitePool) {
    let (app, temp, pool, _, _) = setup_aichat_app_inner(false, Some(port)).await;
    (app, temp, pool)
}

async fn setup_aichat_app_with_mesh() -> (
    axum::Router,
    tempfile::TempDir,
    sqlx::SqlitePool,
    Arc<dlabs_agent_mesh::AgentMesh>,
    Arc<TestMeshNode>,
) {
    let (app, temp, pool, mesh, node) = setup_aichat_app_inner(true, None).await;
    (app, temp, pool, mesh.unwrap(), node.unwrap())
}

async fn setup_aichat_app_inner(
    with_mesh: bool,
    aichatd_port: Option<u16>,
) -> (
    axum::Router,
    tempfile::TempDir,
    sqlx::SqlitePool,
    Option<Arc<dlabs_agent_mesh::AgentMesh>>,
    Option<Arc<TestMeshNode>>,
) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Ensure storage, manifest, and data directories exist
    std::fs::create_dir_all(workspace_root.join("storage").join("ai-chat")).expect("create storage dir");
    std::fs::create_dir_all(workspace_root.join("packages").join("ai-chat")).expect("create package dir");
    std::fs::create_dir_all(workspace_root.join("widgets").join("AiChat")).expect("create widget dir");
    std::fs::write(
        workspace_root.join("widgets").join("AiChat").join("manifest.json"),
        include_str!("../../../widgets/AiChat/manifest.json"),
    )
    .expect("write AiChat manifest");

    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));
    let home_dir = workspace_root.join("home");
    let projects_dir = workspace_root.join("projects");
    std::fs::create_dir_all(&home_dir).expect("create home dir");
    std::fs::create_dir_all(&projects_dir).expect("create projects dir");
    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: workspace_root.join("packages"),
        home_dir: Some(home_dir.clone()),
        projects_dir: Some(projects_dir),
        workspace_dir: Some(workspace_root.clone()),
        ..Default::default()
    };
    let aichatd = match aichatd_port {
        Some(port) => port,
        None => fake_aichatd().await,
    };
    {
        let mut settings = services.settings.write().await;
        settings.insert("kernel.ports".to_string(), json!({"ai_chat": aichatd, "core": 5758}).to_string());
        settings.insert("kernel.home_dir".to_string(), home_dir.to_string_lossy().into_owned());
    }
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));

    // Parse permissions directly from widgets/AiChat/manifest.json (uses narrower workspace.claude / home.claude).
    let manifest: Value = serde_json::from_str(include_str!("../../../widgets/AiChat/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).expect("parse AiChat manifest permissions");
    assert!(perms.files.iter().all(|f| f.scope != "home"), "AiChat must not request whole home scope");
    assert!(perms.files.iter().any(|f| f.scope == "home.claude"));
    assert!(perms.files.iter().any(|f| f.scope == "workspace.claude"));

    // Load AiChat package component
    manager
        .load_package_with_options(
            "ai-chat",
            "1.0.0",
            AICHAT_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load ai-chat package");

    // Run baseline migration into package database
    let baseline_sql = include_str!("../../../widgets/AiChat/server/migrations/0001_baseline.sql");
    let package_opt = manager.get_package("ai-chat").await;
    let pool = package_opt
        .as_ref()
        .and_then(|pkg| pkg.db_pool.clone())
        .expect("ai-chat db pool");

    sqlx::raw_sql(baseline_sql)
        .execute(&pool)
        .await
        .expect("run ai-chat baseline migration");

    let migration = include_str!("../../../widgets/AiChat/server/migrations/0002_provider_neutral_sessions.sql");
    sqlx::raw_sql(migration).execute(&pool).await.expect("run ai-chat provider migration");

    let turns_sql = include_str!("../../../widgets/AiChat/server/migrations/0003_ai_chat_turns.sql");
    sqlx::raw_sql(turns_sql).execute(&pool).await.expect("run ai-chat turns migration");

    let core_pool = dlabs_db::DbPool::connect(workspace_root.join("core.sqlite"))
        .await
        .expect("connect core db");
    dlabs_db::migrate(&core_pool).await.expect("migrate core db");

    let mut cfg = dlabs_config::Config::for_data_dir(workspace_root.clone());
    cfg.workspace_root = workspace_root.clone();
    let mut state = dlabs_http::router::AppState::new()
        .with_config(Arc::new(cfg))
        .with_workspace_root(workspace_root.clone())
        .with_db_pool(core_pool)
        .with_plugin_manager(manager.clone());
    state.load_ai_config().await;

    let mesh_node = if with_mesh {
        state.p2p_service().add_contact(TEAM_MEMBER.to_string(), true, None);
        let node = Arc::new(TestMeshNode::default());
        state = dlabs_http::agent_mesh::attach(
            state,
            node.clone(),
            dlabs_agent_mesh::MeshConfig { enabled: true, async_max_minutes: 240 },
        )
        .await;
        Some(node)
    } else {
        None
    };

    let mesh = state.agent_mesh.clone();
    let app = dlabs_http::router::create_app(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind core test listener");
    let core_port = listener.local_addr().unwrap().port();
    let server_app = app.clone();
    tokio::spawn(async move {
        axum::serve(listener, server_app).await.ok();
    });

    manager.services().settings.write().await.insert(
        "kernel.ports".to_string(),
        json!({"ai_chat": aichatd, "core": core_port}).to_string(),
    );

    (app, temp_dir, pool, mesh, mesh_node)
}

/// A fake aichatd: echoes turns, reports providers and model menus.
async fn fake_aichatd() -> u16 {
    use axum::routing::{get, post};
    let app = axum::Router::new()
        .route(
            "/v1/sessions/{id}/{route}",
            post(|axum::Json(body): axum::Json<Value>| async move {
                let text = body["text"].as_str().unwrap_or("").to_string();
                axum::Json(json!({"reply": format!("Assistant response to: {text}"), "cost_usd": 0.001, "cost_known": true,
                    "usage": {"input_tokens": 10, "output_tokens": 20}}))
            }),
        )
        .route(
            "/v1/models",
            get(|axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>| async move {
                axum::Json(match q.get("provider").map(String::as_str) {
                    Some("agy") => json!({"models": [{"id": "gemini-3.8-flash-medium", "name": "Gemini 3.8 Flash"}]}),
                    _ => json!({"models": [{"id": "opus", "name": "Opus", "efforts": ["low", "high"]}, {"id": "sonnet"}, {"id": "haiku"}]}),
                })
            }),
        )
        .route(
            "/healthz",
            get(|| async {
                axum::Json(json!({"status": "ok", "claude_cli": "/usr/local/bin/claude", "auth": "keychain", "active_sessions": 0, "providers": {
                    "claude": {"available": true, "binary": "/usr/local/bin/claude", "capabilities": ["write_guard"], "isolated_ok": true},
                    "agy": {"available": false, "binary": null, "capabilities": ["write_guard"], "isolated_ok": false},
                    "codex": {"available": false, "binary": null, "capabilities": ["resume"], "isolated_ok": false, "experimental": true}
                }}))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

#[tokio::test]
async fn test_models_and_commands() {
    let (app, _temp, _pool) = setup_aichat_app().await;
    let get = |uri: &'static str| {
        let app = app.clone();
        async move {
            let resp = app.oneshot(Request::builder().uri(uri).method("GET").body(Body::empty()).unwrap()).await.unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            serde_json::from_slice::<Value>(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap()
        }
    };

    // 1. GET /api/ai-chat/models: the CLI's menu from aichatd, for the owner's default provider
    let val = get("/api/ai-chat/models").await;
    assert_eq!(val["provider"], "claude");
    assert_eq!(val["models"][0]["id"], "opus");
    assert_eq!(val["default_model"], "sonnet");
    assert_eq!(val["efforts"], json!(["low", "medium", "high", "xhigh", "max"]));
    let agy = get("/api/ai-chat/models?provider=agy").await;
    assert_eq!((agy["provider"].clone(), agy["models"][0]["id"].clone()), (json!("agy"), json!("gemini-3.8-flash-medium")));
    assert_eq!(get("/api/ai-chat/models?provider=nope").await["provider"], "claude");
    assert_eq!(get("/api/ai-chat/models?session=never-ran").await["provider"], "claude");

    // 2. GET /api/ai-chat/commands reads Project skills from workspace_root/.claude/skills (not projects/),
    // User skills from ~/.claude/skills, and plugin skills under ~/.claude only (normalizing Windows backslashes).
    let (app_w, temp_w, _pool_w) = setup_aichat_app().await;
    let ws_skill = temp_w.path().join(".claude/skills/deploy/SKILL.md");
    std::fs::create_dir_all(ws_skill.parent().unwrap()).unwrap();
    std::fs::write(&ws_skill, "---\nname: deploy\ndescription: App root skill\n---\n").unwrap();

    let wrong_projects_skill = temp_w.path().join("projects/.claude/skills/should-ignore/SKILL.md");
    std::fs::create_dir_all(wrong_projects_skill.parent().unwrap()).unwrap();
    std::fs::write(&wrong_projects_skill, "---\nname: should-ignore\ndescription: Wrong projects dir\n---\n").unwrap();

    let home_dir = temp_w.path().join("home");
    let user_skill = home_dir.join(".claude/skills/personal/SKILL.md");
    std::fs::create_dir_all(user_skill.parent().unwrap()).unwrap();
    std::fs::write(&user_skill, "---\nname: personal\ndescription: User skill\n---\n").unwrap();

    let plug_skill = home_dir.join(".claude/plugins/cache/plug-a/skills/plug-cmd/SKILL.md");
    std::fs::create_dir_all(plug_skill.parent().unwrap()).unwrap();
    std::fs::write(&plug_skill, "---\nname: plug-cmd\ndescription: Plugin skill\n---\n").unwrap();

    let outside_skill = home_dir.join(".claude/plugins/outside/skills/evil/SKILL.md");
    std::fs::create_dir_all(outside_skill.parent().unwrap()).unwrap();
    std::fs::write(&outside_skill, "---\nname: evil\ndescription: Should not load\n---\n").unwrap();

    let reg_path = home_dir.join(".claude/plugins/installed_plugins.json");
    let backslash_plug_path = format!("{}\\.claude\\plugins\\cache\\plug-a", home_dir.display());
    std::fs::write(
        &reg_path,
        json!({
            "plugins": {
                "plug-a@marketplace": [{ "installPath": backslash_plug_path }],
                "evil@marketplace": [{ "installPath": "/tmp/outside-home/.claude/plugins/outside" }]
            }
        })
        .to_string(),
    )
    .unwrap();

    let req = Request::builder()
        .uri("/api/ai-chat/commands")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app_w.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    let cmds = val["commands"].as_array().unwrap();
    assert!(cmds.iter().any(|c| c["id"] == "context"));
    assert!(cmds.iter().any(|c| c["id"] == "cost"));
    assert!(cmds.iter().any(|c| c["id"] == "deploy" && c["source"] == "Project"));
    assert!(cmds.iter().any(|c| c["id"] == "personal" && c["source"] == "User"));
    assert!(cmds.iter().any(|c| c["id"] == "plug-cmd" && c["source"] == "Plugin (plug-a)"));
    assert!(cmds.iter().all(|c| c["id"] != "should-ignore"));
    assert!(cmds.iter().all(|c| c["id"] != "evil"));
}

#[tokio::test]
async fn test_memory_and_persona_read_write() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // 1. Initial memory empty
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "");

    // 2. Update memory
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "content": "Important user notes and preferences." }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Important user notes and preferences.");

    // 3. Verify memory GET
    let req = Request::builder()
        .uri("/api/ai-chat/memory")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Important user notes and preferences.");

    // 4. Initial persona empty
    let req = Request::builder()
        .uri("/api/ai-chat/persona")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "");

    // 5. Update persona
    let req = Request::builder()
        .uri("/api/ai-chat/persona")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "content": "Assistant acts as a Senior Systems Architect." }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["content"], "Assistant acts as a Senior Systems Architect.");
}

#[tokio::test]
async fn test_settings_and_guard_config() {
    let (app, temp, pool) = setup_aichat_app().await;

    // 1. Initial settings: core and AiChat must agree on default enabled=false before first save.
    let core_initial_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/ai/config").method("GET").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(core_initial_resp.status(), StatusCode::OK);
    let core_initial: Value =
        serde_json::from_slice(&core_initial_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(core_initial["enabled"], false);

    let req = Request::builder()
        .uri("/api/ai-chat/settings")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["enabled"], core_initial["enabled"]);
    assert_eq!(val["rate_per_minute"], 12);
    assert_eq!(val["daily_cost_cap"], 5.0);
    assert_eq!(val["default_provider"], "claude");
    assert_eq!(val["connection"]["daemon_running"], true);
    for (provider, label) in [("claude", "Claude Code"), ("agy", "Antigravity"), ("codex", "Codex")] {
        assert_eq!(val["providers"][provider]["label"], label);
    }
    assert_eq!(val["providers"]["claude"]["available"], true);
    assert_eq!(val["providers"]["agy"]["daemon"]["isolated_ok"], false);

    // 1b. One-time migration: legacy ai_chat_config KV migrates into core setting("ai") once and is deleted from KV.
    sqlx::query("INSERT OR REPLACE INTO _kv (key, value, expires_at) VALUES ('ai_chat_config', ?, NULL)")
        .bind(json!({ "enabled": true, "rate_per_minute": 42, "system_message": "Legacy prompt" }).to_string())
        .execute(&pool)
        .await
        .unwrap();
    let migrated_resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/ai-chat/settings").method("GET").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(migrated_resp.status(), StatusCode::OK);
    let migrated: Value = serde_json::from_slice(&migrated_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(migrated["enabled"], true);
    assert_eq!(migrated["rate_per_minute"], 42);
    assert_eq!(migrated["system_message"], "Legacy prompt");
    let remaining_legacy: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _kv WHERE key = 'ai_chat_config'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining_legacy, 0, "legacy KV entry must be removed once migrated");

    // 2. Update settings: toggle AI enabled to false (and confirm legacy KV is NOT recreated on save)
    let req = Request::builder()
        .uri("/api/ai-chat/settings")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "enabled": false,
            "rate_per_minute": 30,
            "daily_cost_cap": 10.0,
            "currency": "usd",
            "usd_to_idr_rate": 16000.0,
            "default_provider": "claude",
            "default_model": "claude-3-5-sonnet-20241022",
            "system_message": "Always answer concisely."
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["enabled"], false);
    assert_eq!(val["rate_per_minute"], 30);
    assert_eq!(val["daily_cost_cap"], 10.0);
    assert_eq!(val["system_message"], "Always answer concisely.");
    let kv_after_save: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _kv WHERE key = 'ai_chat_config'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kv_after_save, 0, "saving settings must stop writing legacy ai_chat_config KV");

    // 3. Verify core GET /api/ai/config received the toggle
    let req = Request::builder()
        .uri("/api/ai/config")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let core_cfg: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(core_cfg["enabled"], false);
    assert_eq!(core_cfg["system_message"], "Always answer concisely.");

    // 4. Toggle back to enabled = true
    let req = Request::builder()
        .uri("/api/ai-chat/settings")
        .method("PUT")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "enabled": true
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["enabled"], true);

    // 5. Verify core GET /api/ai/config reflects true
    let req = Request::builder()
        .uri("/api/ai/config")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let core_cfg: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(core_cfg["enabled"], true);

    // 6. Verify value survives restart (load_ai_config on fresh AppState connected to the same core DB)
    let core_pool = dlabs_db::DbPool::connect(temp.path().join("core.sqlite")).await.unwrap();
    let restarted_state = dlabs_http::router::AppState::new()
        .with_workspace_root(temp.path().to_path_buf())
        .with_db_pool(core_pool);
    restarted_state.load_ai_config().await;
    assert_eq!(restarted_state.ai_config_service().get()["enabled"], true);
    assert_eq!(restarted_state.ai_config_service().get()["system_message"], "Always answer concisely.");
}

#[tokio::test]
async fn test_agent_confirmations() {
    use dlabs_agent_mesh::{AgentCard, Capability, HandlerOutput, Mode, ProjectRef};
    let (app, _temp, pool, mesh, node) = setup_aichat_app_with_mesh().await;

    // Register local action capability & peer card + project roster matching upstream AgentMeshToolsTest.php:154-164.
    mesh.registry
        .register(AgentCard::new(
            "tracker",
            "Tracker",
            vec![
                Capability::new(
                    "tracker.plant",
                    Mode::Action,
                    false,
                    "Plant a task",
                    Arc::new(|_| Box::pin(async {
                        Ok(HandlerOutput::Fields(json!({ "summary": "Planted", "status": "done" }).as_object().unwrap().clone()))
                    })),
                )
                .unwrap(),
            ],
        ))
        .unwrap();
    let project = ProjectRef::new("dproject", "uid-1", SELF_PEER).unwrap();
    mesh.roster_publish(&project, "Proj", None, &json!([{ "endpoint_id": TEAM_MEMBER, "display_name": "Rifan" }]))
        .await
        .unwrap();
    let stored = mesh
        .peer_cards_store(
            TEAM_MEMBER,
            &json!({ "agent": "tracker", "capabilities": [{ "id": "tracker.plant", "mode": "action", "model": false }] }),
        )
        .await
        .unwrap();
    assert_eq!(stored, "stored");

    // 1. Initial confirmations empty
    let req = Request::builder().uri("/api/ai-chat/agent/confirmations").method("GET").body(Body::empty()).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(val["confirmations"].as_array().unwrap().is_empty());

    // 2. Insert local & peer pending confirmations
    sqlx::query(
        "INSERT INTO ai_chat_agent_confirmations (
            id, kind, target, peer, capability, project_ref, args, question, thread_id,
            summary, status, corr_id, result, created_at, updated_at
        ) VALUES
        ('conf-local-1', 'action', 'local', NULL, 'tracker.plant', NULL, '{}', '', '', 'Plant a task', 'pending', 'c-local', NULL, datetime('now'), datetime('now')),
        ('conf-peer-1', 'action', 'peer', ?, 'tracker.plant', ?, '{}', '', '', 'Ask Rifan to plant', 'pending', 'c-peer', NULL, datetime('now'), datetime('now'))",
    )
    .bind(TEAM_MEMBER)
    .bind(project.to_value().to_string())
    .execute(&pool)
    .await
    .unwrap();

    // 3. Confirmations list has 2 items
    let req = Request::builder().uri("/api/ai-chat/agent/confirmations").method("GET").body(Body::empty()).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["confirmations"].as_array().unwrap().len(), 2);

    // 4. Approve local confirmation -> sent + done
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-local-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["confirmation"]["status"], "sent");
    assert_eq!(val["confirmation"]["result"]["status"], "done");

    // 5. Duplicate approve -> 409
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-local-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // 6. Approve peer confirmation -> sent + pending and dispatches agent.action_request over mailbox
    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-peer-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["confirmation"]["status"], "sent");
    assert_eq!(val["confirmation"]["result"]["status"], "pending");
    let sent = node.sent.lock().unwrap();
    assert_eq!(sent.iter().filter(|(to, msg_type, _)| to == TEAM_MEMBER && msg_type == "agent.action_request").count(), 1);
}

#[tokio::test]
async fn test_agent_confirmations_returns_failed_when_mesh_unavailable() {
    let (app, _temp, pool) = setup_aichat_app().await;
    sqlx::query(
        "INSERT INTO ai_chat_agent_confirmations (
            id, kind, target, peer, capability, project_ref, args, question, thread_id,
            summary, status, corr_id, result, created_at, updated_at
        ) VALUES (
            'conf-503-1', 'action', 'local', NULL, 'dproject.create_file', NULL, '{}',
            'Allow file creation?', 't-1', 'Create main.rs', 'pending', 'c-1', NULL,
            datetime('now'), datetime('now')
        )",
    )
    .execute(&pool)
    .await
    .unwrap();

    let req = Request::builder()
        .uri("/api/ai-chat/agent/confirmations/conf-503-1/approve")
        .method("POST")
        .header("x-dlabsos-request", "1")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let val: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(val["confirmation"]["status"], "failed");
    assert_eq!(val["confirmation"]["result"]["status"], "failed");
}

#[tokio::test]
async fn test_session_scope_binding_and_message_turn() {
    let (app, _temp, _pool) = setup_aichat_app().await;

    // Enable AI via settings endpoint (core default is disabled).
    let enable_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ai-chat/settings")
                .method("PUT")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "enabled": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(enable_resp.status(), StatusCode::OK);

    // 1. Initial state
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/state")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["peer_data"], false);

    // 2. Reject P2P contact session
    let req = Request::builder()
        .uri("/api/ai-chat/p2p-test-session/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({ "text": "Hello contact!" }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 3. First scoped message on session-a
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Hello assistant from DProject!",
            "scope": {
                "provider": "dproject",
                "ref": { "project_id": 101 },
                "peer_content": true
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(val["reply"].as_str().unwrap().contains("Assistant response"));
    assert_eq!(val["peer_data"], true);

    // 4. Repeated send with identical scope -> 200 OK
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Second question from DProject!",
            "scope": {
                "provider": "dproject",
                "ref": { "project_id": 101 }
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 5. Send with different scope -> 422 Unprocessable
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/message")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(json!({
            "text": "Trying to use DCode scope here!",
            "scope": {
                "provider": "dcode",
                "ref": { "file": "main.rs" }
            }
        }).to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 6. Verify session state now has peer_data true
    let req = Request::builder()
        .uri("/api/ai-chat/session-a/state")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(val["peer_data"], true);

    // 7. Recall query searches past messages
    let req = Request::builder()
        .uri("/api/ai-chat/recall?q=DProject")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let val: Value = serde_json::from_slice(&body).unwrap();
    assert!(!val["results"].as_array().unwrap().is_empty());
}

// ---------- background turns (AiChatTurnTest.php) ----------

#[derive(Clone)]
enum TurnReply {
    Running,
    Done(u16, Value),
    Lost,
}

#[derive(Clone, Default)]
struct TurnDaemon {
    posts: Arc<std::sync::Mutex<Vec<Value>>>,
    replies: Arc<std::sync::Mutex<std::collections::VecDeque<TurnReply>>>,
}

/// A daemon whose `/turns` answers 202 and whose `/v1/turns/{id}` follows a script.
async fn fake_aichatd_turns() -> (u16, TurnDaemon) {
    use axum::routing::{get, post};
    let state = TurnDaemon::default();
    let recorded = Arc::clone(&state.posts);
    let script = Arc::clone(&state.replies);
    let app = axum::Router::new()
        .route(
            "/v1/sessions/{id}/turns",
            post(move |axum::Json(body): axum::Json<Value>| {
                let recorded = Arc::clone(&recorded);
                async move {
                    recorded.lock().unwrap().push(body);
                    (axum::http::StatusCode::ACCEPTED, axum::Json(json!({ "turn_id": "t", "status": "running" })))
                }
            }),
        )
        .route(
            "/v1/turns/{id}",
            get(move |axum::extract::Path(id): axum::extract::Path<String>| {
                let script = Arc::clone(&script);
                async move {
                    let reply = script.lock().unwrap().pop_front().unwrap_or(TurnReply::Running);
                    match reply {
                        TurnReply::Running => (axum::http::StatusCode::OK, axum::Json(json!({ "turn_id": id, "status": "running" }))),
                        TurnReply::Done(status, body) => (
                            axum::http::StatusCode::OK,
                            axum::Json(json!({ "turn_id": id, "status": "done", "http_status": status, "body": body })),
                        ),
                        TurnReply::Lost => (
                            axum::http::StatusCode::NOT_FOUND,
                            axum::Json(json!({ "error": "Unknown turn; aichatd may have restarted since it began." })),
                        ),
                    }
                }
            }),
        )
        .route("/v1/models", get(|| async { axum::Json(json!({ "models": [{"id": "sonnet"}] })) }))
        .route(
            "/healthz",
            get(|| async { axum::Json(json!({ "status": "ok", "providers": {} })) }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    (port, state)
}

async fn enable_ai(app: &axum::Router) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ai-chat/settings")
                .method("PUT")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "enabled": true }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

async fn send(app: &axum::Router, session: &str, text: &str) -> (StatusCode, Value) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/ai-chat/{session}/message"))
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "text": text }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn get_turn(app: &axum::Router, session: &str, turn: &str) -> (StatusCode, Value) {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/ai-chat/{session}/turns/{turn}"))
                .method("GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = resp.status();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn settings_spent(app: &axum::Router) -> f64 {
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/ai-chat/settings").method("GET").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["spent_today"].as_f64().unwrap_or(0.0)
}

async fn package_rows(pool: &sqlx::SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql).fetch_one(pool).await.unwrap()
}

#[tokio::test]
async fn a_send_answers_202_and_hands_the_turn_to_the_daemon() {
    let (port, daemon) = fake_aichatd_turns().await;
    let (app, _temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (status, body) = send(&app, "session-t1", "hello").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body} posts={:?}", daemon.posts.lock().unwrap());
    assert_eq!(body["status"], "running");
    assert!(body["turn_id"].as_str().is_some_and(|id| id.len() >= 8));

    let posts = daemon.posts.lock().unwrap().clone();
    assert_eq!(posts.len(), 1);
    let posted = &posts[0];
    assert_eq!(posted["turn_id"], body["turn_id"]);
    let callback = posted["callback_url"].as_str().unwrap();
    assert!(callback.ends_with(&format!("/api/ai-chat/turns/{}/done", body["turn_id"].as_str().unwrap())), "{callback}");
}

#[tokio::test]
async fn a_finished_turn_is_closed_once_with_usage_and_history() {
    let (port, daemon) = fake_aichatd_turns().await;
    daemon.replies.lock().unwrap().extend([
        TurnReply::Running,
        TurnReply::Done(200, json!({ "reply": "hello back", "cost_usd": 0.25, "usage": { "input_tokens": 3, "output_tokens": 4 }, "resume_handle": "r-1" })),
    ]);
    let (app, _temp, pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (_, sent) = send(&app, "session-t2", "hello").await;
    let turn = sent["turn_id"].as_str().unwrap().to_string();

    let (status, running) = get_turn(&app, "session-t2", &turn).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(running["status"], "running");

    let (status, done) = get_turn(&app, "session-t2", &turn).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["reply"], "hello back");
    assert_eq!(done["usage"], json!({ "input_tokens": 3, "output_tokens": 4 }));
    assert_eq!(done["cost_usd"], 0.25);

    // A second poll reads the stored row; the turn is never booked twice.
    let (_, again) = get_turn(&app, "session-t2", &turn).await;
    assert_eq!(again["status"], "done");
    assert_eq!(package_rows(&pool, "SELECT COUNT(*) FROM ai_chat_messages WHERE session_id = 'session-t2'").await, 2);
    let spent: f64 = sqlx::query_scalar("SELECT total_cost_usd FROM ai_chat_sessions WHERE id = 'session-t2'").fetch_one(&pool).await.unwrap();
    assert!((spent - 0.25).abs() < 1e-9, "cost booked once, got {spent}");
}

#[tokio::test]
async fn a_failed_turn_reports_the_daemon_error_and_charges_its_cost() {
    let (port, daemon) = fake_aichatd_turns().await;
    daemon.replies.lock().unwrap().push_back(TurnReply::Done(422, json!({ "error": "The CLI refused.", "cost_usd": 0.5 })));
    let (app, _temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (_, sent) = send(&app, "session-t3", "hello").await;
    let turn = sent["turn_id"].as_str().unwrap().to_string();
    let (_, failed) = get_turn(&app, "session-t3", &turn).await;
    assert_eq!(failed["status"], "failed");
    assert!(failed["message"].as_str().unwrap().contains("The CLI refused."), "{failed}");
    // A failed turn charges the daily counter, not the chat's total.
    let spent = settings_spent(&app).await;
    assert!((spent - 0.5).abs() < 1e-9, "a failed turn still charges, got {spent}");
}

#[tokio::test]
async fn a_turn_lost_by_a_restarted_daemon_fails() {
    let (port, daemon) = fake_aichatd_turns().await;
    daemon.replies.lock().unwrap().push_back(TurnReply::Lost);
    let (app, _temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (_, sent) = send(&app, "session-t4", "hello").await;
    let turn = sent["turn_id"].as_str().unwrap().to_string();
    let (_, lost) = get_turn(&app, "session-t4", &turn).await;
    assert_eq!(lost["status"], "failed", "{lost}");
    assert!(lost["message"].as_str().unwrap().contains("restarted"), "{lost}");
}

#[tokio::test]
async fn one_turn_at_a_time_per_chat_and_turns_are_private_to_their_chat() {
    let (port, _daemon) = fake_aichatd_turns().await;
    let (app, _temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (status, sent) = send(&app, "session-t5", "hello").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let turn = sent["turn_id"].as_str().unwrap().to_string();

    let (status, busy) = send(&app, "session-t5", "again").await;
    assert_eq!(status, StatusCode::CONFLICT, "{busy}");
    assert!(busy["message"].as_str().unwrap().contains("still being written"));

    let (status, _) = get_turn(&app, "session-other", &turn).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a turn is read only through its own chat");

    // Another chat is free while the first is writing.
    let (status, _) = send(&app, "session-t6", "hello").await;
    assert_eq!(status, StatusCode::ACCEPTED);
}

#[tokio::test]
async fn an_unreachable_daemon_refuses_the_send_without_a_row() {
    // Nothing listens on this port.
    let port = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap().port()
    };
    let (app, _temp, pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (status, body) = send(&app, "session-t7", "hello").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body["message"].as_str().unwrap().contains("aichatd is unreachable"), "{body}");
    assert_eq!(package_rows(&pool, "SELECT COUNT(*) FROM ai_chat_turns").await, 0);
}

#[tokio::test]
async fn the_done_callback_closes_the_turn() {
    let (port, daemon) = fake_aichatd_turns().await;
    daemon.replies.lock().unwrap().push_back(TurnReply::Done(200, json!({ "reply": "via callback", "cost_usd": 0.1 })));
    let (app, _temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    let (_, sent) = send(&app, "session-t8", "hello").await;
    let turn = sent["turn_id"].as_str().unwrap().to_string();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/ai-chat/turns/{turn}/done"))
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let (_, closed) = get_turn(&app, "session-t8", &turn).await;
    assert_eq!(closed["status"], "done");
    assert_eq!(closed["reply"], "via callback");
}

#[tokio::test]
async fn codex_without_its_own_login_never_reaches_the_daemon() {
    let (port, daemon) = fake_aichatd_turns().await;
    let (app, temp, _pool) = setup_aichat_app_with_turns(port).await;
    enable_ai(&app).await;

    // A runnable binary with no `<home>/auth.json`: installed, but not logged in.
    let binary = temp.path().join("codex");
    std::fs::write(&binary, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/ai/config")
                .method("PUT")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "providers": { "codex": { "binary_path": binary.to_string_lossy() } } }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(resp.status().is_success());

    // The settings payload carries the core's reason, so the panel can label the provider.
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/api/ai-chat/settings").method("GET").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let settings: Value = serde_json::from_slice(&resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(settings["providers"]["codex"]["reason"], "needs_own_login", "{settings}");
    assert_eq!(settings["providers"]["codex"]["available"], false);

    let put = |body: Value| {
        let app = app.clone();
        async move {
            app.oneshot(
                Request::builder()
                    .uri("/api/ai-chat/settings")
                    .method("PUT")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
        }
    };
    assert!(put(json!({ "default_provider": "codex" })).await.status().is_success());

    let (status, body) = send(&app, "session-codex", "hello").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let message = body["message"].as_str().unwrap_or_default();
    assert!(message.contains("CODEX_HOME="), "{message}");
    assert!(message.contains("codex login"), "{message}");
    assert!(daemon.posts.lock().unwrap().is_empty(), "the gate refuses before any daemon call");
}
