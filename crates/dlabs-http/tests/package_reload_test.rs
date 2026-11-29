#![allow(clippy::unwrap_used)]

//! The running server picks up a package that appeared or vanished, and announces it only once it is loaded.

use dlabs_config::Config;
use dlabs_events::PluginChanged;
use dlabs_http::router::AppState;
use dlabs_plugin_host::{CompileCache, HostEngine, PluginHostManager, PluginHostServices};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use tempfile::TempDir;

const MANIFEST: &str = include_str!("../../../plugins/DNote/manifest.json");
const WASM: &[u8] = include_bytes!("../../../plugins/DNote/server/backend.wasm");

struct Fixture {
    state: AppState,
    manager: Arc<PluginHostManager>,
    workspace: TempDir,
    bus: Arc<dlabs_events::EventBus>,
}

async fn fixture() -> Fixture {
    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join("plugins")).unwrap();
    let config = Arc::new(Config::for_data_dir(workspace.path().to_path_buf()));
    let bus = Arc::new(dlabs_events::EventBus::new(64));
    let services = PluginHostServices {
        base_packages_dir: config.packages_data_dir(),
        event_bus: bus.clone(),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        Arc::new(HostEngine::new().unwrap()),
        Arc::new(CompileCache::new(workspace.path().join("cache"))),
        Arc::new(services),
    ));
    let state = AppState::new()
        .with_workspace_root(workspace.path().to_path_buf())
        .with_config(config)
        .with_plugin_manager(manager.clone())
        .with_event_bus(bus.clone());
    Fixture { state, manager, workspace, bus }
}

fn write_package(workspace: &Path, folder: &str) {
    let dir = workspace.join("plugins").join(folder);
    std::fs::create_dir_all(dir.join("server")).unwrap();
    std::fs::write(dir.join("manifest.json"), MANIFEST).unwrap();
    std::fs::write(dir.join("server/backend.wasm"), WASM).unwrap();
}

async fn post_reload(state: &AppState) -> (u16, Value) {
    let app = dlabs_http::create_app(state.clone());
    let response = tower::ServiceExt::oneshot(
        app,
        axum::http::Request::builder()
            .method("POST")
            .uri("/api/packages/reload")
            .header("x-dlabsos-request", "true")
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn reload_loads_a_new_package_and_unloads_a_removed_one() {
    let f = fixture().await;
    let mut events = f.bus.subscribe::<PluginChanged>().await;

    // Nothing on disk yet: reload is a no-op, not an error.
    let (status, body) = post_reload(&f.state).await;
    assert_eq!(status, 200);
    assert_eq!(body["loaded"], json!([]));
    assert_eq!(body["unloaded"], json!([]));
    assert!(f.manager.get_package("dnote").await.is_none());

    // A package written after boot is loaded by the reload, and `PluginChanged` arrives after it is loaded.
    write_package(f.workspace.path(), "DNote");
    let (status, body) = post_reload(&f.state).await;
    assert_eq!(status, 200);
    assert_eq!(body["loaded"], json!(["dnote"]));
    assert_eq!(body["failed"], json!([]));
    assert!(f.manager.get_package("dnote").await.is_some());
    let event = tokio::time::timeout(std::time::Duration::from_secs(2), events.recv())
        .await
        .expect("reload publishes PluginChanged")
        .unwrap();
    assert_eq!(event.plugin_id, "dnote");
    assert_eq!(event.action, "installed");
    assert!(f.manager.get_package("dnote").await.is_some(), "the event must follow the load");

    // Removing the folder unloads the slug, so its routes and jobs stop answering.

    std::fs::remove_dir_all(f.workspace.path().join("plugins/DNote")).unwrap();
    let (status, body) = post_reload(&f.state).await;
    assert_eq!(status, 200);
    assert_eq!(body["unloaded"], json!(["dnote"]));
    assert!(f.manager.get_package("dnote").await.is_none());

    // A second reload with no change answers the same empty lists.
    let (_, body) = post_reload(&f.state).await;
    assert_eq!(body["loaded"], json!([]));
    assert_eq!(body["unloaded"], json!([]));
}

#[tokio::test]
async fn installing_a_package_announces_it_only_after_the_backend_loaded() {
    let f = fixture().await;
    // Pack the package from outside the workspace, so the install path is the one under test.
    let src = f.workspace.path().join("src");
    std::fs::create_dir_all(src.join("server")).unwrap();
    std::fs::write(src.join("manifest.json"), MANIFEST).unwrap();
    std::fs::write(src.join("server/backend.wasm"), WASM).unwrap();
    std::fs::create_dir_all(src.join("frontend/dist")).unwrap();
    std::fs::write(src.join("frontend/dist/main.js"), "export function mount() {}").unwrap();
    let out = f.workspace.path().join("dist");
    std::fs::create_dir_all(&out).unwrap();
    let archive = dlabs_plugin_host::installer::PackageInstaller::pack(&src, &out).unwrap();
    std::fs::remove_dir_all(&src).unwrap();

    let mut events = f.bus.subscribe::<PluginChanged>().await;
    let app = dlabs_http::create_app(f.state.clone());
    let body = json!({ "path": archive.to_str().unwrap(), "consent": true });
    let response = tower::ServiceExt::oneshot(
        app,
        axum::http::Request::builder()
            .method("POST")
            .uri("/api/packages/install")
            .header("x-dlabsos-request", "true")
            .header("content-type", "application/json")
            .body(axum::body::Body::from(body.to_string()))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), 200);
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let installed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(installed["backend_loaded"], true);

    let event = tokio::time::timeout(std::time::Duration::from_secs(2), events.recv())
        .await
        .expect("install publishes PluginChanged")
        .unwrap();
    assert_eq!(event.plugin_id, "dnote");
    assert_eq!(event.action, "installed");
    assert!(f.manager.get_package("dnote").await.is_some(), "the event must follow the backend load");
}
