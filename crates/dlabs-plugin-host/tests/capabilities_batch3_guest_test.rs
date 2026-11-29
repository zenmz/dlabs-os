#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
use dlabs_plugin_host::capabilities::core::{CoreProvider, ProjectInfo, TaskInfo};

use axum::body::to_bytes;
use dlabs_crypt::{Encrypter, Key};
use dlabs_licensing::{LicenseService, LicenseStore, TrialService};
use dlabs_plugin_host::capabilities::licensing::{LicenseFuture, LicenseResolver};
use dlabs_events::EventBus;
use dlabs_plugin_host::cache::CompileCache;
use dlabs_plugin_host::engine::HostEngine;
use dlabs_plugin_host::manager::PluginHostManager;
use dlabs_plugin_host::permissions::PackagePermissions;
use dlabs_plugin_host::state::PluginHostServices;
use dlabs_realtime::{Broadcaster, RealtimeConfig, RealtimeState};

const TEST_GUEST_WASM: &[u8] = include_bytes!("../fixtures/test_guest.wasm");

fn create_test_manager(temp_dir: &std::path::Path) -> Arc<PluginHostManager> {
    let engine = Arc::new(HostEngine::new().expect("Failed to create engine"));
    let cache = Arc::new(CompileCache::new(temp_dir.join("cache")));

    let key = Key::from_bytes([0x55; 32]);
    let encrypter = Arc::new(Encrypter::new(key, Vec::new()));
    let broadcaster = Arc::new(Broadcaster::new(RealtimeState::new(
        RealtimeConfig::default(),
    )));

    let services = Arc::new(PluginHostServices {
        settings: Arc::new(RwLock::new(HashMap::new())),
        encrypter: Some(encrypter),
        i18n: Arc::new(dlabs_i18n::I18n::default()),
        base_packages_dir: temp_dir.join("packages"),
        projects_dir: Some(temp_dir.join("projects")),
        home_dir: Some(temp_dir.join("home")),
        workspace_dir: None,
        http_client: reqwest::Client::new(),
        event_bus: Arc::new(EventBus::default()),
        broadcaster: Some(broadcaster),
        job_queue: None,
        p2p: None,
        license_resolver: Arc::new(RwLock::new(None)),
        core_provider: Arc::new(RwLock::new(None)),
        notify_sink: Arc::new(RwLock::new(None)),
        agent_base_url: None,
        package_caller: Arc::new(RwLock::new(None)),
        package_admin: Arc::new(RwLock::new(None)),
        keyvault_storage: None,
    });

    Arc::new(PluginHostManager::with_services(engine, cache, services))
}

/// In-memory host core: one project and its tasks.
#[derive(Default)]
struct MemoryCore {
    projects: Vec<ProjectInfo>,
    tasks: std::sync::Mutex<HashMap<String, TaskInfo>>,
}

#[async_trait::async_trait]
impl CoreProvider for MemoryCore {
    async fn get_projects(&self) -> Vec<ProjectInfo> {
        self.projects.clone()
    }

    async fn get_task(&self, task_id: &str) -> Option<TaskInfo> {
        self.tasks.lock().unwrap().get(task_id).cloned()
    }

    async fn update_task(&self, task_id: &str, status: &str) -> Result<(), String> {
        let mut tasks = self.tasks.lock().unwrap();
        let task = tasks.get_mut(task_id).ok_or_else(|| format!("task-not-found: {task_id}"))?;
        task.status = status.to_string();
        Ok(())
    }

    async fn machine_id(&self) -> Result<(String, String), String> {
        Ok(("test".to_string(), "0000-test".to_string()))
    }

    fn ai_enabled(&self) -> bool {
        false
    }

    fn agent_base_url(&self) -> String {
        "http://127.0.0.1:9".to_string()
    }
}

/// Resolver over a real license store, with fixed manifest `license` blocks per slug.
struct StoreLicenseResolver {
    store: LicenseStore,
    license: LicenseService,
    manifests: HashMap<String, serde_json::Value>,
}

impl LicenseResolver for StoreLicenseResolver {
    fn package_decision<'a>(&'a self, package_slug: &'a str) -> LicenseFuture<'a> {
        Box::pin(async move {
            self.license
                .package_status(&self.store, self.manifests.get(package_slug))
                .await
                .map_err(|error| error.to_string())
        })
    }
}

async fn licensing_hostcall(manager: &PluginHostManager) -> serde_json::Value {
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/licensing")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn test_guest_capabilities_batch3_all_granted_and_cross_package_call() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());
    manager.register_dispatcher().await;

    let core = Arc::new(MemoryCore {
        projects: vec![ProjectInfo {
            id: "core-proj-1".into(),
            name: "DLabs Desktop".into(),
            path: "/path/to/desktop".into(),
            created_at: "2026-01-01T00:00:00Z".into(),
        }],
        tasks: std::sync::Mutex::new(HashMap::from([(
            "task-1".to_string(),
            TaskInfo {
                id: "task-1".into(),
                title: "Port DContainer".into(),
                status: "in_progress".into(),
                project_id: Some("core-proj-1".into()),
            },
        )])),
    });
    manager.services().set_core_provider(core.clone()).await;

    // Load package A
    let perms_a = PackagePermissions::allow_all();
    manager
        .load_package_with_options(
            "test-pkg-a",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms_a),
            None,
        )
        .await
        .unwrap();

    // Load package B (target for cross-package extension calls)
    let perms_b = PackagePermissions::allow_all();
    manager
        .load_package_with_options(
            "test-pkg-b",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms_b),
            None,
        )
        .await
        .unwrap();

    // 1. P2P: retrieve node identity
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/p2p?action=identity")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["identity"], "");

    // 2. Licensing: the hostcall reports the product's real state from the license store
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    sqlx::query(
        "INSERT INTO license_entitlement_cache (license_id, product_id, node_pubkey, kind, state, effective_expiry, reason_code) \
         VALUES ('lic-guest', 'plugin:test-guest', NULL, 'subscription', 'active', 4102444800, NULL)",
    )
    .execute(db.pool().inner())
    .await
    .unwrap();
    let license_block = serde_json::json!({ "required": true, "product_id": "plugin:test-guest" });
    let manifests = ["test-pkg-a", "test-batch3-granted"]
        .into_iter()
        .map(|slug| (slug.to_string(), license_block.clone()))
        .collect();
    manager
        .services()
        .set_license_resolver(Arc::new(StoreLicenseResolver {
            store: LicenseStore::new(db.pool().inner().clone()),
            license: LicenseService::new(TrialService::new("test-machine".to_string())),
            manifests,
        }))
        .await;

    let json = licensing_hostcall(&manager).await;
    assert_eq!(json["status"], "ok");
    assert_eq!(json["valid"], true);
    assert_eq!(json["tier"], "active");

    sqlx::query("UPDATE license_entitlement_cache SET state = 'revoked', reason_code = 'fraud'")
        .execute(db.pool().inner())
        .await
        .unwrap();
    let json = licensing_hostcall(&manager).await;
    assert_eq!(json["valid"], false);
    assert_eq!(json["tier"], "revoked");

    // 3. Core: get projects count
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/core")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["count"], 1);

    // 4. Core: update workspace task
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/core?action=update_task")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");

    assert_eq!(core.get_task("task-1").await.unwrap().status, "completed");

    // 5. Cross-package extension call: test-pkg-a calls test-pkg-b
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-a/cap/packages")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-a", req).await;
    assert_eq!(resp.status(), 200);
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["result"]["point"], "my_extension");
    assert_eq!(json["result"]["method"], "echo");
    assert_eq!(json["result"]["echo"]["ping"], "pong");
}

#[tokio::test]
async fn test_guest_capabilities_batch3_permission_denied() {
    let temp_dir = tempfile::tempdir().unwrap();
    let manager = create_test_manager(temp_dir.path());
    manager.register_dispatcher().await;

    let mut perms = PackagePermissions::default();
    perms.p2p = false;
    perms.licensing = false;
    perms.core = false;
    perms.packages = HashSet::new(); // no target packages allowed

    manager
        .load_package_with_options(
            "test-pkg-denied",
            "1.0.0",
            TEST_GUEST_WASM,
            None,
            Some(perms),
            None,
        )
        .await
        .unwrap();

    // 1. P2P denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/p2p?action=identity")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: p2p");

    // 2. Licensing query for other package denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/licensing?pkg=other")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: licensing:other-pkg");

    // 3. Core update task denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/core?action=update_task")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: core");

    // 4. Packages call denied
    let req = axum::extract::Request::builder()
        .method("POST")
        .uri("/test-pkg-denied/cap/packages?target=disallowed")
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = manager.dispatch_http("test-pkg-denied", req).await;
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["error"], "permission-denied: packages:disallowed-pkg");
}
