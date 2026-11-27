#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use dlabs_core::{
    AiConfigService, AiOneShotService, DaemonHealthService, DesktopIconsManager, DockOrderManager, P2pPairingService,
    P2pService, PackageRepoGuard, PairingJoinRequest, PairingStatus, RunnerClient, SidebarWidthsManager,
    WidgetLayoutManager, WindowLayoutManager, WindowState, format_uptime,
};
use serde_json::json;

#[tokio::test]
async fn test_p2p_and_pairing_service() {
    let p2p = Arc::new(P2pService::new("http://127.0.0.1:4040", "http://127.0.0.1:4040"));
    let pairing = P2pPairingService::new(p2p.clone());

    // Initial identity and contacts are absent until configured.
    assert!(p2p.endpoint_id().is_empty());
    assert!(p2p.list_contacts(false).is_empty());

    // Add contact
    let peer_ep = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_string();
    p2p.add_contact(peer_ep.clone(), false, Some("Peer Node B".to_string()));
    assert_eq!(p2p.list_contacts(true).len(), 1);

    // Local name override
    assert!(p2p.set_local_name(&peer_ep, Some("Staging Server".to_string())));

    // Pairing lifecycle; approval side effects (trusted contact) live in the HTTP layer.
    let session = pairing.create_session(pairing.facade_host(Some("Pairing Tablet".to_string())), None);
    assert_eq!(session.pin.len(), 6);
    assert!(session.qr_payload.contains(&session.pin));
    assert_eq!(
        pairing.get_session(&session.token).expect("session").status,
        PairingStatus::Pending
    );

    // Join with PIN
    let joined = pairing
        .join_session(
            &session.pin,
            PairingJoinRequest {
                endpoint_id: "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210".to_string(),
                name: Some("QA Tablet".to_string()),
                ca_pubkey: None,
            },
        )
        .expect("Join session should succeed");
    assert_eq!(joined.status, PairingStatus::Requested);

    // Confirm session
    let confirmed = pairing
        .confirm_session(&session.token, true)
        .expect("Confirm session should succeed");
    assert_eq!(confirmed.status, PairingStatus::Approved);
    assert_eq!(confirmed.client.expect("client").name, "QA Tablet");
}

#[tokio::test]
async fn test_ai_config_and_one_shot() {
    let home = tempfile::tempdir().unwrap();
    let config = Arc::new(AiConfigService::with_home(home.path()));
    let cfg = config.get();
    assert_eq!(cfg["default_provider"], "claude");
    assert_eq!(cfg["isolated_provider"], "claude");
    assert_eq!(cfg["enabled"], false);
    assert_eq!(cfg["providers"]["agy"]["default_model"], "gemini-3.8-flash-medium");

    // a fake aichatd: the in-process agent runtime over a mock driver
    let manager = Arc::new(dlabs_agent::AgentManager::new(Arc::new(dlabs_agent::MockDriver::with_response("Logs look fine."))));
    let addr = "127.0.0.1:0".parse().unwrap();
    let handle = dlabs_agent::start_agent_server(dlabs_agent::AgentServerConfig { addr, allow_origin: "*".into() }, manager).await.unwrap();
    let one_shot = AiOneShotService::new(config.clone()).with_aichatd(format!("http://{}", handle.addr));

    assert_eq!(one_shot.prompt("Analyze system logs", None).await, None, "disabled AI answers nothing");
    config.update(json!({ "enabled": true }));
    assert_eq!(one_shot.prompt("Analyze system logs", None).await.as_deref(), Some("Logs look fine."));

    let claude = one_shot.request_body("hi", None);
    assert_eq!(claude["model"], "sonnet");
    assert!(claude.get("provider").is_none());

    config.update(json!({ "default_provider": "codex" }));
    assert_eq!(config.get()["default_provider"], "codex");
    let codex = one_shot.request_body("hi", Some("gpt-5.4"));
    assert_eq!((codex["provider"].clone(), codex["tools"].clone(), codex["ephemeral"].clone()), (json!("codex"), json!([]), json!(true)));
    assert_eq!(codex["model"], "gpt-5.4");

    config.update(json!({ "default_provider": "gpt" }));
    assert!(one_shot.request_body("hi", None).get("provider").is_none(), "an unknown provider falls back to Claude");
    handle.shutdown();
}

#[test]
fn test_ai_config_detects_models_and_normalizes_updates() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".gemini/antigravity-cli")).unwrap();
    std::fs::write(home.path().join(".gemini/antigravity-cli/settings.json"), r#"{"model": "Gemini 4 Hydrogen (Medium)"}"#).unwrap();
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    std::fs::write(home.path().join(".claude/settings.json"), r#"{"model": "opus"}"#).unwrap();
    std::fs::create_dir_all(home.path().join(".codex-dlabsos")).unwrap();
    std::fs::write(home.path().join(".codex-dlabsos/config.toml"), "model_provider = \"x\"\nmodel = \"gpt-5.6\"\n").unwrap();

    let config = AiConfigService::with_home(home.path());
    let cfg = config.get();
    assert_eq!(cfg["providers"]["agy"]["default_model"], "gemini-4-hydrogen-medium");
    assert_eq!(cfg["providers"]["agy"]["models"], json!(["gemini-4-hydrogen-medium"]));
    assert_eq!(cfg["providers"]["claude"]["models"], json!(["opus", "sonnet"]));
    assert_eq!(cfg["providers"]["codex"]["default_model"], "gpt-5.6");
    assert_eq!(cfg["providers"]["codex"]["models"][0], "gpt-5.6");

    let updated = config.update(json!({
        "providers": { "agy": { "models": [" a ", "a", "", "b"] } },
        "mcp_endpoints": [
            { "name": "remote", "url": "https://mcp.example.com/mcp/x" },
            { "name": "self", "url": "http://127.0.0.1:5758/mcp/dlabs" },
            { "name": "", "url": "" }
        ]
    }));
    assert_eq!(updated["providers"]["agy"]["models"], json!(["a", "b"]));
    assert_eq!(updated["providers"]["agy"]["default_model"], "gemini-4-hydrogen-medium");
    assert_eq!(updated["mcp_endpoints"], json!([{ "name": "remote", "url": "https://mcp.example.com/mcp/x", "bearer_token_env": "" }]));

    let status = config.provider_status();
    for (provider, label) in [("claude", "Claude Code"), ("agy", "Antigravity"), ("codex", "Codex")] {
        assert_eq!(status[provider]["label"], label);
        assert!(status[provider]["searched_paths"].as_array().unwrap().iter().any(|p| p.as_str().unwrap().contains(provider)));
    }
    // Codex is available only with a binary and its own login; the core reports the home it reads.
    assert_eq!(status["codex"]["home"], home.path().join(".codex-dlabsos").to_string_lossy().into_owned());
    assert_eq!(status["codex"]["reason"], if status["codex"]["binary"].is_string() { "needs_own_login" } else { "not_installed" });
}

#[test]
fn test_codex_is_available_only_with_its_own_login() {
    let home = tempfile::tempdir().unwrap();
    let binary = home.path().join("codex");
    std::fs::write(&binary, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let config = AiConfigService::with_home(home.path());
    config.update(json!({ "providers": { "codex": { "binary_path": binary.to_string_lossy() } } }));
    let codex_home = home.path().join(".codex-dlabsos");

    assert!(config.binary_path("codex").is_some());
    assert_eq!(config.unavailable_reason("codex"), Some("needs_own_login"));
    assert_eq!(config.provider_status()["codex"]["available"], false);

    std::fs::create_dir_all(&codex_home).unwrap();
    std::fs::write(codex_home.join("auth.json"), "{}").unwrap();
    assert_eq!(config.unavailable_reason("codex"), None);
    assert_eq!(config.provider_status()["codex"]["available"], true);
    assert!(config.provider_status()["codex"]["reason"].is_null());
}

#[tokio::test]
async fn test_daemon_health_service_against_real_supervisor() {
    let root = tempfile::tempdir().unwrap();
    let handle = dlabs_supervisor::start_supervisor_server(dlabs_supervisor::SupervisorConfig {
        addr: "127.0.0.1:0".parse().unwrap(),
        root: root.path().to_path_buf(),
        package_roots: Vec::new(),
        log_dir: root.path().join("logs"),
        token: "valid-token-32-chars-long-abc1234".to_string(),
        allow_origin: String::new(),
        in_process: Vec::new(),
    })
    .await
    .unwrap();

    let health = DaemonHealthService::new(Some(RunnerClient::from_handle(&handle)), root.path());
    let status = health.get_daemons_status().await;
    assert_eq!(status["runner_online"], true);
    assert_eq!(status["runner_installed"], true);
    assert_eq!(status["summary"]["total"], 0);
    assert!(status["system"]["memory"]["current_bytes"].as_u64().unwrap() > 0);
    assert!(status["system"]["disk"]["total_bytes"].as_u64().unwrap() > 0);
    assert!(health.get_daemon_detail("nope").await.unwrap().is_none());
    assert!(health.execute_action("p2p", "explode").await.unwrap_err().contains("Unsupported action"));

    // A wrong token is refused by the supervisor instead of silently reading as offline.
    let wrong = RunnerClient::new(format!("http://{}", handle.addr()), Some("wrong-token-wrong-token-wrong".into()));
    assert!(wrong.units().await.unwrap_err().contains("401"));
    handle.shutdown().await;

    // --no-sidecars: no supervisor, reported honestly.
    let disabled = DaemonHealthService::new(None, root.path()).get_daemons_status().await;
    assert_eq!(disabled["runner_installed"], false);
    assert_eq!(disabled["runner_online"], false);
    assert!(disabled["system"]["disk"].is_object());
}

#[test]
fn test_uptime_format_matches_upstream() {
    assert_eq!(format_uptime(59), "59d");
    assert_eq!(format_uptime(125), "2m 5d");
    assert_eq!(format_uptime(3725), "1j 2m");
}

#[test]
fn test_support_utilities() {
    // 1. Window layout
    let win_mgr = WindowLayoutManager::new();
    win_mgr.update_window(WindowState {
        id: "win-1".to_string(),
        title: "DWebEnv".to_string(),
        x: 100,
        y: 100,
        width: 800,
        height: 600,
        is_minimized: false,
        is_maximized: false,
        z_index: 10,
    });
    assert_eq!(win_mgr.get_layout().len(), 1);
    assert!(win_mgr.close_window("win-1"));
    assert_eq!(win_mgr.get_layout().len(), 0);

    // 2. Widget layout
    let widget_mgr = WidgetLayoutManager::new();
    let entry = widget_mgr.set_position("ai-chat:panel", 5, 2).expect("Position within bounds");
    assert_eq!(entry.col, 5);
    assert_eq!(entry.row, 2);
    assert!(widget_mgr.set_position("ai-chat:panel", 30, 20).is_err());

    // 3. Dock order
    let dock_mgr = DockOrderManager::new();
    assert_eq!(dock_mgr.get_order().len(), 3);
    dock_mgr.set_order(vec!["dsystem".to_string(), "dcode".to_string()]);
    assert_eq!(dock_mgr.get_order().len(), 2);

    // 4. Desktop icons
    let icons_mgr = DesktopIconsManager::new();
    assert_eq!(icons_mgr.get_icons().len(), 2);

    // 5. Sidebar widths
    let widths_mgr = SidebarWidthsManager::new();
    widths_mgr.set_width("dcode", 320);
    assert_eq!(widths_mgr.get_widths().get("dcode"), Some(&320));

    // 6. Package guard
    assert!(PackageRepoGuard::is_protected("dsystem"));
    assert!(!PackageRepoGuard::is_protected("custom-plugin"));
    assert!(PackageRepoGuard::validate_uninstall("dsystem").is_err());
    assert!(PackageRepoGuard::validate_uninstall("custom-plugin").is_ok());
}
