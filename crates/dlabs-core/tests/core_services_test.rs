#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use dlabs_core::{
    AiConfigService, AiOneShotService, DaemonHealthService, DatabaseService, DesktopIconsManager,
    DockOrderManager, P2pAgentService, P2pPairingService, P2pService, P2pTaskHandoverService,
    PackageRepoGuard, SidebarWidthsManager, WidgetLayoutManager, WindowLayoutManager,
    WindowState, WorkflowService, WorkspaceActivityLogger,
};
use serde_json::json;

#[tokio::test]
async fn test_p2p_and_pairing_service() {
    let p2p = Arc::new(P2pService::new("http://127.0.0.1:4040", "http://127.0.0.1:4040"));
    let pairing = P2pPairingService::new(p2p.clone());

    // 1. Initial contact and self endpoint
    let self_ep = p2p.endpoint_id();
    assert_eq!(self_ep.len(), 64);
    assert!(!p2p.list_contacts(false).is_empty());

    // 2. Add contact
    let peer_ep = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".to_string();
    p2p.add_contact(peer_ep.clone(), false, Some("Peer Node B".to_string()));
    assert_eq!(p2p.list_contacts(true).len(), 2);

    // 3. Local name override
    assert!(p2p.set_local_name(&peer_ep, Some("Staging Server".to_string())));

    // 4. Pairing lifecycle
    let session = pairing.create_session(Some("Pairing Tablet".to_string()));
    assert_eq!(session.pin.len(), 6);
    assert!(session.qr_payload.contains(&session.pin));
    assert_eq!(session.status, "pending");

    // Join with PIN
    let joined = pairing
        .join_session(
            &session.pin,
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210".to_string(),
            Some("QA Tablet".to_string()),
        )
        .expect("Join session should succeed");
    assert_eq!(joined.status, "joined");

    // Confirm session
    let confirmed = pairing
        .confirm_session(&session.token, true)
        .expect("Confirm session should succeed");
    assert_eq!(confirmed.status, "confirmed");

    // Contact should now be added and trusted
    let contacts = p2p.list_contacts(true);
    let qa_contact = contacts
        .iter()
        .find(|c| c.endpoint_id == "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        .expect("New peer contact should be added after confirmation");
    assert!(qa_contact.trusted);
}

#[tokio::test]
async fn test_p2p_agent_and_task_handover() {
    let p2p = Arc::new(P2pService::new("http://127.0.0.1:4040", "http://127.0.0.1:4040"));
    let agent = Arc::new(P2pAgentService::new(p2p.clone()));
    let handover = P2pTaskHandoverService::new(p2p.clone(), agent.clone());

    // 1. Resolve contact by partial name
    let resolved = agent
        .resolve_contact("Architect")
        .expect("Should resolve Architect contact");
    assert_eq!(resolved.endpoint_id.len(), 64);

    // 2. Delegate task to peer
    let res = handover
        .delegate_task(
            42,
            "Architect",
            Some("Please review architecture".to_string()),
            Some(json!({ "workflow_id": "wf-1" })),
        )
        .expect("Delegation should succeed");
    assert_eq!(res.task_id, 42);
    assert_eq!(res.status, "pending");

    // 3. Self-delegation should fail
    let self_ep = p2p.endpoint_id();
    let err = handover.delegate_task(43, &self_ep, None, None);
    assert!(err.is_err());
    assert!(err.unwrap_err().contains("Cannot delegate a task to this node itself"));
}

#[test]
fn test_database_service() {
    let db_service = DatabaseService::new();

    // 1. Engine normalization
    assert_eq!(db_service.normalize_engine("postgres"), "pgsql");
    assert_eq!(db_service.normalize_engine("MySQL"), "mariadb");
    assert_eq!(db_service.normalize_engine("sqlite"), "sqlite");

    // 2. Sanitization
    assert_eq!(db_service.sanitize("My-Cool Project!"), "My_Cool_Project_");

    // 3. Provision for project
    let result = db_service.create_for_project("shop-app", Some("pgsql"));
    assert_eq!(result.db_name, "shop_app");
    assert_eq!(result.db_user, "shop_app_usr");
    assert_eq!(result.port, 5432);
    assert_eq!(result.engine, "pgsql");
    assert_eq!(result.password.len(), 16);

    let retrieved = db_service
        .get_database("shop_app")
        .expect("Database should be recorded");
    assert_eq!(retrieved.db_name, "shop_app");
}

#[tokio::test]
async fn test_ai_config_and_one_shot() {
    let config = Arc::new(AiConfigService::new());
    let one_shot = AiOneShotService::new(config.clone());

    let cfg = config.get();
    assert_eq!(cfg["default_provider"], "claude");

    // Update config
    config.update(json!({
        "default_provider": "codex"
    }));
    assert_eq!(config.get()["default_provider"], "codex");

    // Prompt one-shot
    let reply = one_shot
        .prompt("Analyze system logs", None)
        .await
        .expect("Should receive reply");
    assert!(reply.contains("Analyze system logs"));
    assert!(reply.contains("codex"));
}

#[test]
fn test_workflow_and_artifact_service() {
    let logger = Arc::new(WorkspaceActivityLogger::new());
    let wf_service = WorkflowService::new(Some(logger.clone()));

    // 1. Create workflow
    let wf = wf_service.create_workflow(
        "Build Auth Module",
        Some("Implement secure authentication".to_string()),
        Some(json!({ "repo": "core" })),
    );
    assert_eq!(wf.title, "Build Auth Module");
    assert_eq!(wf.steps.len(), 4);
    assert_eq!(wf.current_step, 0);

    // 2. Store artifact
    let artifact = wf_service.store_artifact(
        "auth-spec.md",
        "# Auth Specification\nOAuth2 and P2P trust tokens.",
        Some(wf.uuid.clone()),
        Some("step-1".to_string()),
        None,
        Some("Architect Agent".to_string()),
        Some("text/markdown".to_string()),
    );
    assert_eq!(artifact.name, "auth-spec.md");
    assert_eq!(artifact.sha256_hash.len(), 64);

    // 3. Advance workflow step
    let advanced = wf_service
        .advance_workflow(&wf.uuid, "Architecture spec approved")
        .expect("Advance should succeed");
    assert_eq!(advanced.current_step, 1);

    // 4. Check activities logged
    let activities = logger.list(10);
    assert!(activities.len() >= 2);
    assert!(activities.iter().any(|a| a.activity_type == "workflow_created"));
    assert!(activities.iter().any(|a| a.activity_type == "workflow_advanced"));
}

#[test]
fn test_daemon_health_service() {
    let logger = Arc::new(WorkspaceActivityLogger::new());
    let health = DaemonHealthService::new(Some(logger.clone()));

    let status = health.get_daemons_status();
    assert_eq!(status["summary"]["total"], 3);
    assert_eq!(status["summary"]["running"], 3);

    // Restart daemon unit
    let restarted = health
        .restart_daemon("p2p", "High memory usage", "agent", "Self-healing Agent")
        .expect("Restart should succeed");
    assert_eq!(restarted.slug, "p2p");
    assert_eq!(restarted.uptime_seconds, 0);

    // Check activity logged
    let activities = logger.list(5);
    assert!(activities.iter().any(|a| a.activity_type == "daemon_restarted"));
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
