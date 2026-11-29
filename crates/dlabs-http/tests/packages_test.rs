#![allow(clippy::unwrap_used)]

use dlabs_http::packages::manifest::{PackageManifest, scan_manifests_in_dir};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn test_package_manifest_parsing_all_fields() {
    let manifest_json = json!({
        "slug": "dcode-server",
        "name": "Code Server",
        "version": "0.1.0",
        "description": "Full VS Code in workspace",
        "compat": {
            "min_kernel": "1.3.0"
        },
        "backend": "DCodeServer",
        "width": 1280,
        "height": 800,
        "icon": "app-window",
        "category": "development",
        "i18n": {
            "default": "en",
            "available": ["en", "id"]
        },
        "protected": true,
        "surfaces": [
            {
                "id": "editor",
                "kind": "window"
            }
        ],
        "apiBase": "/api/plugins/dcode-server",
        "kind": "native",
        "provision": {
            "node": ">=18"
        },
        "daemon": {
            "name": "code-server",
            "runtime": "standalone",
            "port": 3050,
            "program": ["code-server", "--bind-addr", "127.0.0.1:{PORT}"],
            "cwd": "{HOME}",
            "env": {
                "HOME": "{HOME}"
            },
            "health": {
                "type": "tcp",
                "port": 3050
            },
            "schedule": {
                "every": "60s"
            },
            "stop_timeout": 5
        }
    });

    let manifest: PackageManifest = serde_json::from_value(manifest_json).unwrap();
    assert_eq!(manifest.slug, "dcode-server");
    assert_eq!(manifest.name, "Code Server");
    assert_eq!(manifest.version.as_deref(), Some("0.1.0"));
    assert_eq!(manifest.width, Some(1280));
    assert_eq!(manifest.height, Some(800));
    assert_eq!(
        manifest.api_base.as_deref(),
        Some("/api/plugins/dcode-server")
    );
    assert_eq!(manifest.protected, Some(true));
    assert!(manifest.daemon.is_some());

    let daemon = manifest.daemon.unwrap();
    assert_eq!(daemon["name"], "code-server");
    assert_eq!(daemon["port"], 3050);
}

#[test]
fn test_scan_manifests_in_directory() {
    let dir = tempdir().unwrap();
    let p1 = dir.path().join("pkg1");
    let p2 = dir.path().join("pkg2");
    let p3 = dir.path().join("ignored_file");

    std::fs::create_dir_all(&p1).unwrap();
    std::fs::create_dir_all(&p2).unwrap();
    std::fs::write(&p3, "not a dir").unwrap();

    std::fs::write(
        p1.join("manifest.json"),
        r#"{"slug": "pkg-1", "name": "Package 1"}"#,
    )
    .unwrap();

    std::fs::write(
        p2.join("manifest.json"),
        r#"{"slug": "pkg-2", "name": "Package 2", "headless": true}"#,
    )
    .unwrap();

    let manifests = scan_manifests_in_dir(dir.path());
    assert_eq!(manifests.len(), 2);
    assert_eq!(manifests[0].slug, "pkg-1");
    assert_eq!(manifests[1].slug, "pkg-2");
    assert_eq!(manifests[1].headless, Some(true));
}

#[tokio::test]
async fn test_package_frontend_assets_and_enrichment() {
    use dlabs_http::create_app;
    use dlabs_http::router::AppState;
    use tokio::net::TcpListener;

    let temp = tempdir().unwrap();
    let plugins_dir = temp.path().join("plugins");
    let dnote_dir = plugins_dir.join("DNote");
    let frontend_dist = dnote_dir.join("frontend").join("dist");
    let frontend_lang = dnote_dir.join("frontend").join("lang");

    std::fs::create_dir_all(&frontend_dist).unwrap();
    std::fs::create_dir_all(&frontend_lang).unwrap();

    let manifest_json = json!({
        "slug": "dnote",
        "name": "DNote",
        "frontend": {
            "dist": "frontend/dist/main.js",
            "css": "frontend/dist/style.css",
            "cards": "frontend/dist/cards.js"
        }
    });

    std::fs::write(
        dnote_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest_json).unwrap(),
    )
    .unwrap();

    std::fs::write(frontend_dist.join("main.js"), "console.log('dnote');").unwrap();
    std::fs::write(frontend_dist.join("style.css"), ".dnote { color: red; }").unwrap();
    std::fs::write(frontend_lang.join("en.json"), r#"{"title": "Notes"}"#).unwrap();

    let state = AppState::new()
        .with_workspace_root(temp.path().to_path_buf());

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();

    // 1. GET /api/plugins should return enriched manifest
    let res = client
        .get(format!("http://{addr}/api/plugins"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let list: Vec<serde_json::Value> = res.json().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["slug"], "dnote");
    assert_eq!(
        list[0]["bundle_url"],
        "/api/plugins/dnote/frontend/dist/main.js"
    );
    assert_eq!(
        list[0]["css_url"],
        "/api/plugins/dnote/frontend/dist/style.css"
    );
    assert_eq!(
        list[0]["cards_url"],
        "/api/plugins/dnote/frontend/dist/cards.js"
    );

    // 2. GET /api/plugins/dnote/frontend/dist/main.js
    let res = client
        .get(format!(
            "http://{addr}/api/plugins/dnote/frontend/dist/main.js"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/javascript; charset=utf-8"
    );
    let text = res.text().await.unwrap();
    assert_eq!(text, "console.log('dnote');");

    // 3. GET /api/plugins/dnote/frontend/lang/en.json
    let res = client
        .get(format!(
            "http://{addr}/api/plugins/dnote/frontend/lang/en.json"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert_eq!(
        res.headers().get("content-type").unwrap(),
        "application/json"
    );

    // 4. Non-existent file in frontend directory returns 404
    let res = client
        .get(format!(
            "http://{addr}/api/plugins/dnote/frontend/dist/nonexistent.js"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_http_package_installer_api() {
    use dlabs_http::create_app;
    use dlabs_http::router::AppState;
    use dlabs_plugin_host::installer::PackageInstaller;
    use tokio::net::TcpListener;

    let temp = tempdir().unwrap();
    let src_pkg = temp.path().join("my_source");
    std::fs::create_dir_all(&src_pkg).unwrap();

    let manifest = serde_json::json!({
        "slug": "webpkg",
        "name": "Web Package",
        "version": "1.0.0",
        "backend": "WebPkg",
        "permissions": {
            "db": true,
            "http": ["api.dlabs.dev"]
        }
    });

    std::fs::write(
        src_pkg.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let dist_dir = temp.path().join("dist");
    std::fs::create_dir_all(&dist_dir).unwrap();
    let archive_path = PackageInstaller::pack(&src_pkg, &dist_dir).unwrap();

    let ws_dir = temp.path().join("workspace");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let state =
        AppState::new().with_workspace_root(ws_dir.clone());

    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();

    // 1. POST /api/packages/inspect
    let res = client
        .post(format!("http://{addr}/api/packages/inspect"))
        .json(&serde_json::json!({
            "path": archive_path.to_str().unwrap()
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let inspect_body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(inspect_body["ok"], true);
    assert_eq!(inspect_body["slug"], "webpkg");
    assert_eq!(inspect_body["requires_consent"], true);

    // 2. POST /api/packages/install (without consent -> should fail)
    let res = client
        .post(format!("http://{addr}/api/packages/install"))
        .json(&serde_json::json!({
            "path": archive_path.to_str().unwrap(),
            "consent": false
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::BAD_REQUEST);
    let fail_body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(fail_body["error"], "consent_required");

    // 3. POST /api/packages/install (with consent -> should succeed)
    let res = client
        .post(format!("http://{addr}/api/packages/install"))
        .json(&serde_json::json!({
            "path": archive_path.to_str().unwrap(),
            "consent": true
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let install_body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(install_body["ok"], true);
    assert_eq!(install_body["slug"], "webpkg");

    let installed_dir = ws_dir.join("plugins").join("WebPkg");
    assert!(installed_dir.exists());

    // 4. POST /api/packages/uninstall
    let res = client
        .post(format!("http://{addr}/api/packages/uninstall"))
        .json(&serde_json::json!({
            "slug": "webpkg",
            "purge": true
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let uninstall_body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(uninstall_body["ok"], true);
    assert!(!installed_dir.exists());

    // 5. Test DSystem alias: POST /api/plugins/dsystem/install with multipart
    let archive_bytes = std::fs::read(&archive_path).unwrap();
    let part = reqwest::multipart::Part::bytes(archive_bytes)
        .file_name("webpkg.dlpkg")
        .mime_str("application/octet-stream")
        .unwrap();
    let form = reqwest::multipart::Form::new()
        .part("package", part)
        .text("consent", "true");

    let res = client
        .post(format!("http://{addr}/api/plugins/dsystem/install"))
        .header("x-dlabsos-request", "true")
        .multipart(form)
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let dsystem_body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(dsystem_body["ok"], true);
    assert_eq!(dsystem_body["slug"], "webpkg");
    assert!(installed_dir.exists());

    // 6. Test DSystem alias: POST /api/plugins/dsystem/uninstall
    let res = client
        .post(format!("http://{addr}/api/plugins/dsystem/uninstall"))
        .json(&serde_json::json!({
            "slug": "webpkg",
            "purge": true
        }))
        .send()
        .await
        .unwrap();

    assert_eq!(res.status(), reqwest::StatusCode::OK);
    assert!(!installed_dir.exists());
}

async fn serve_workspace(ws_dir: std::path::PathBuf) -> std::net::SocketAddr {
    let state = dlabs_http::router::AppState::new().with_workspace_root(ws_dir);
    let app = dlabs_http::create_app(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

fn pack_manifest(root: &std::path::Path, manifest: &serde_json::Value) -> std::path::PathBuf {
    let src = root.join("src");
    std::fs::create_dir_all(src.join("frontend/dist")).unwrap();
    std::fs::write(src.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(src.join("frontend/main.js"), "").unwrap();
    std::fs::write(src.join("frontend/dist/main.js"), "").unwrap();
    let dist = root.join("dist");
    std::fs::create_dir_all(&dist).unwrap();
    dlabs_plugin_host::installer::PackageInstaller::pack(&src, &dist).unwrap()
}

async fn post_package(addr: std::net::SocketAddr, route: &str, archive: &std::path::Path) -> (u16, serde_json::Value) {
    let res = reqwest::Client::new()
        .post(format!("http://{addr}/api/plugins/dsystem/{route}"))
        .json(&json!({ "path": archive.to_str().unwrap(), "consent": true }))
        .send()
        .await
        .unwrap();
    (res.status().as_u16(), res.json().await.unwrap())
}

#[tokio::test]
async fn test_inspect_lists_permissions_with_labels_and_marks_new_ones_on_upgrade() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("workspace");
    let installed = json!({
        "slug": "greeting", "name": "Greeting", "version": "1.0.0", "backend": "Greeting",
        "sdk": "^1.0", "surfaces": { "widget": {} }, "permissions": []
    });
    std::fs::create_dir_all(ws.join("widgets/Greeting")).unwrap();
    std::fs::write(ws.join("widgets/Greeting/manifest.json"), installed.to_string()).unwrap();

    let mut upgrade = installed.clone();
    upgrade["version"] = json!("9.9.9");
    upgrade["permissions"] = json!(["p2p.contacts"]);
    let archive = pack_manifest(temp.path(), &upgrade);

    let addr = serve_workspace(ws).await;
    let (status, body) = post_package(addr, "inspect", &archive).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["slug"], "greeting");
    assert_eq!(body["kind"], "widget");
    assert_eq!(body["installed"], true);
    assert_eq!(body["installed_version"], "1.0.0");
    assert_eq!(body["compatible"], true);
    assert_eq!(body["permissions"][0]["name"], "p2p.contacts");
    assert_eq!(body["permissions"][0]["label"], "Read your contacts");
    assert_eq!(body["permissions"][0]["new"], true);
}

#[tokio::test]
async fn test_upgrading_a_pre_sdk_package_marks_nothing_new() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("workspace");
    let installed = json!({ "slug": "zz-legacy", "name": "ZZ", "version": "1.0.0", "backend": "ZzLegacy" });
    std::fs::create_dir_all(ws.join("plugins/ZzLegacy")).unwrap();
    std::fs::write(ws.join("plugins/ZzLegacy/manifest.json"), installed.to_string()).unwrap();

    let mut upgrade = installed.clone();
    upgrade["sdk"] = json!("^1.0");
    upgrade["permissions"] = json!(["appearance.write"]);
    let archive = pack_manifest(temp.path(), &upgrade);

    let addr = serve_workspace(ws).await;
    let (status, body) = post_package(addr, "inspect", &archive).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["permissions"][0]["new"], false);
}

#[tokio::test]
async fn test_inspect_reports_an_unmet_sdk_without_installing() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();
    let archive = pack_manifest(
        temp.path(),
        &json!({ "slug": "zz-inspect", "name": "ZZ", "version": "1.0.0", "backend": "ZzInspect", "sdk": "^9.0" }),
    );

    let addr = serve_workspace(ws.clone()).await;
    let (status, body) = post_package(addr, "inspect", &archive).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["compatible"], false);
    assert_eq!(body["installed"], false);
    assert!(body["reason"].is_string());
    assert!(!ws.join("plugins/ZzInspect").exists());
}

#[tokio::test]
async fn test_failed_install_returns_a_translatable_key() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("workspace");
    std::fs::create_dir_all(&ws).unwrap();
    let archive = pack_manifest(
        temp.path(),
        &json!({ "slug": "zz-inspect", "name": "ZZ", "version": "1.0.0", "backend": "ZzInspect", "sdk": "^9.0" }),
    );

    let addr = serve_workspace(ws.clone()).await;
    let (status, body) = post_package(addr, "install", &archive).await;
    assert_eq!(status, 422, "{body}");
    assert_eq!(body["key"], "dsystem::errors.install_failed");
    assert!(!ws.join("plugins/ZzInspect").exists());
}

#[tokio::test]
async fn test_dsystem_items_expose_sdk_and_permissions() {
    let temp = tempdir().unwrap();
    let ws = temp.path().join("workspace");
    std::fs::create_dir_all(ws.join("plugins/ZzItem")).unwrap();
    std::fs::write(
        ws.join("plugins/ZzItem/manifest.json"),
        json!({ "slug": "zz-item", "name": "ZZ", "backend": "ZzItem", "sdk": "^1.0", "permissions": ["background", 7] }).to_string(),
    )
    .unwrap();

    let addr = serve_workspace(ws).await;
    let body: serde_json::Value = reqwest::get(format!("http://{addr}/api/plugins/dsystem/items"))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let item = &body["plugins"][0];
    assert_eq!(item["sdk"], "^1.0");
    assert_eq!(item["permissions"], json!(["background"]));
}

#[tokio::test]
async fn test_bundle_and_install_roots_are_both_served() {
    let temp = tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installs = temp.path().join("data/workspace");
    let write = |dir: std::path::PathBuf, manifest: serde_json::Value| {
        std::fs::create_dir_all(dir.join("frontend")).unwrap();
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
        std::fs::write(dir.join("frontend/main.js"), format!("// {}", manifest["slug"])).unwrap();
    };
    write(bundle.join("plugins/ZzShipped"), json!({ "slug": "zz-shipped", "name": "Shipped", "version": "1.0.0" }));
    write(installs.join("plugins/ZzShadow"), json!({ "slug": "zz-shipped", "name": "Shadow", "version": "9.0.0" }));
    write(installs.join("plugins/ZzExtra"), json!({ "slug": "zz-extra", "name": "Extra", "version": "1.0.0" }));
    write(installs.join("widgets/ZzGadget"), json!({ "slug": "zz-gadget", "name": "Gadget", "version": "1.0.0" }));

    let mut config = dlabs_config::Config::for_data_dir(temp.path().join("data"));
    config.workspace_root = bundle.clone();
    config.install_root = Some(installs.clone());
    let state = dlabs_http::router::AppState::new().with_config(std::sync::Arc::new(config));
    let app = dlabs_http::create_app(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let get_json = |path: &str| {
        let url = format!("http://{addr}{path}");
        async move { reqwest::get(url).await.unwrap().json::<serde_json::Value>().await.unwrap() }
    };

    let plugins = get_json("/api/plugins").await;
    let names: Vec<&str> = plugins.as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Shipped", "Extra"], "the bundle shadows an installed copy of a built-in slug");
    assert_eq!(get_json("/api/widgets/zz-gadget").await["name"], "Gadget");

    let script = reqwest::get(format!("http://{addr}/api/plugins/zz-extra/frontend/main.js")).await.unwrap();
    assert_eq!(script.status(), 200);
    assert_eq!(script.text().await.unwrap(), "// \"zz-extra\"");

    let items = get_json("/api/plugins/dsystem/items").await;
    let removable = |slug: &str| items["plugins"].as_array().unwrap().iter().find(|i| i["slug"] == slug).unwrap()["removable"].clone();
    assert_eq!(removable("zz-shipped"), false, "shipped packages are built in");
    assert_eq!(removable("zz-extra"), true);
    assert_eq!(items["widgets"][0]["slug"], "zz-gadget");

    let clash = pack_manifest(&temp.path().join("clash"), &json!({ "slug": "zz-shipped", "name": "Clash", "version": "2.0.0" }));
    let (status, body) = post_package(addr, "install", &clash).await;
    assert_eq!(status, 422, "{body}");
    assert!(!installs.join("plugins/Clash").exists());

    let fresh = pack_manifest(&temp.path().join("fresh"), &json!({ "slug": "zz-fresh", "name": "Fresh", "version": "1.0.0", "backend": "ZzFresh" }));
    let (status, body) = post_package(addr, "install", &fresh).await;
    assert_eq!(status, 200, "{body}");
    assert!(installs.join("plugins/ZzFresh/manifest.json").is_file());
    assert!(!bundle.join("plugins/ZzFresh").exists());
}

#[tokio::test]
async fn test_desktop_updater_integration_for_non_git_installs() {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct MockDesktopUpdater {
        applied: AtomicBool,
        restarted: AtomicBool,
        check_error: AtomicBool,
        events: Mutex<Vec<&'static str>>,
    }

    #[async_trait::async_trait]
    impl dlabs_http::DesktopUpdater for MockDesktopUpdater {
        async fn check(&self) -> Result<Option<dlabs_http::DesktopUpdateInfo>, String> {
            if self.check_error.load(Ordering::SeqCst) {
                return Err("release feed unreachable".into());
            }
            Ok(Some(dlabs_http::DesktopUpdateInfo {
                current_version: "1.0.0".into(),
                target_version: "1.1.0".into(),
                body: Some("Release notes".into()),
            }))
        }

        async fn apply(&self) -> Result<bool, String> {
            self.applied.store(true, Ordering::SeqCst);
            self.events.lock().unwrap().push("apply");
            Ok(true)
        }

        fn restart(&self) {
            self.restarted.store(true, Ordering::SeqCst);
            self.events.lock().unwrap().push("restart");
        }
    }

    let temp = tempdir().unwrap();
    let data_dir = temp.path().join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let pool = dlabs_db::DbPool::connect(data_dir.join("core.sqlite")).await.unwrap();
    dlabs_db::migrate(&pool).await.unwrap();
    let mut config = dlabs_config::Config::for_data_dir(data_dir);
    config.workspace_root = temp.path().join("installed_bundle");
    std::fs::create_dir_all(&config.workspace_root).unwrap();

    // 0. Headless bundle (no .git and no DesktopUpdater) omits "core" from /updates and reports "unavailable" on /updates/core
    let headless_app = dlabs_http::create_app(
        dlabs_http::AppState::new()
            .with_config(std::sync::Arc::new(config.clone()))
            .with_db_pool(pool.clone()),
    );
    let headless_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let headless_addr = headless_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(headless_listener, headless_app).await;
    });

    let client = reqwest::Client::new();
    let headless_list = client
        .get(format!("http://{headless_addr}/api/plugins/dsystem/updates"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert!(!headless_list["repos"].as_array().unwrap().iter().any(|r| r["name"] == "core"));

    let headless_core = client
        .get(format!("http://{headless_addr}/api/plugins/dsystem/updates/core"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(headless_core["state"], "unavailable");

    // 1. With DesktopUpdater attached: list includes core row
    let updater_mock = std::sync::Arc::new(MockDesktopUpdater {
        applied: AtomicBool::new(false),
        restarted: AtomicBool::new(false),
        check_error: AtomicBool::new(false),
        events: Mutex::new(Vec::new()),
    });
    let state = dlabs_http::AppState::new()
        .with_config(std::sync::Arc::new(config))
        .with_db_pool(pool.clone())
        .with_desktop_updater(updater_mock.clone());
    let app = dlabs_http::create_app(state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let list_res = client
        .get(format!("http://{addr}/api/plugins/dsystem/updates"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();

    let repos = list_res["repos"].as_array().unwrap();
    assert!(repos.iter().any(|r| r["name"] == "core"), "updates list must include core row");

    // 2. Fetching status for core delegates to DesktopUpdater::check()
    let core_status = client
        .get(format!("http://{addr}/api/plugins/dsystem/updates/core"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();

    assert_eq!(core_status["name"], "core");
    assert_eq!(core_status["state"], "behind");
    assert_eq!(core_status["behind"], 1);
    assert!(core_status["incoming"][0].as_str().unwrap().contains("v1.1.0 available"));

    // 3. Apply check() error surfaces ok: false instead of being dropped
    updater_mock.check_error.store(true, Ordering::SeqCst);
    let err_apply = client
        .post(format!("http://{addr}/api/plugins/dsystem/updates/apply"))
        .header("origin", format!("http://{addr}"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(err_apply["ok"], false);
    assert!(err_apply["output"].as_str().unwrap().contains("release feed unreachable"));
    updater_mock.check_error.store(false, Ordering::SeqCst);

    // 4. Applying updates installs first, writes last_run, returns HTTP response, THEN restarts asynchronously
    let apply_res = client
        .post(format!("http://{addr}/api/plugins/dsystem/updates/apply"))
        .header("origin", format!("http://{addr}"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();

    assert_eq!(apply_res["ok"], true);
    assert!(updater_mock.applied.load(Ordering::SeqCst), "apply() must have completed");
    assert!(
        !updater_mock.restarted.load(Ordering::SeqCst),
        "restart() must not fire before HTTP response is returned"
    );
    updater_mock.events.lock().unwrap().push("response_received");

    let list_after = client
        .get(format!("http://{addr}/api/plugins/dsystem/updates"))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert!(list_after["last_run"].is_object(), "last_run must be persisted before restart");

    let mut waited_restart = false;
    for _ in 0..40 {
        if updater_mock.restarted.load(Ordering::SeqCst) {
            waited_restart = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(waited_restart, "delayed restart() must run after HTTP response");
    assert_eq!(
        *updater_mock.events.lock().unwrap(),
        vec!["apply", "response_received", "restart"]
    );
}

#[tokio::test]
async fn test_packed_package_install_serves_prebuilt_frontend() {
    use dlabs_http::create_app;
    use dlabs_http::router::AppState;
    use dlabs_plugin_host::installer::PackageInstaller;
    use tokio::net::TcpListener;

    let temp = tempdir().unwrap();
    let src = temp.path().join("src-ext");
    std::fs::create_dir_all(src.join("frontend/dist")).unwrap();
    std::fs::write(
        src.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "slug": "dprobe",
            "name": "DProbe",
            "version": "1.0.0",
            "compat": { "min_kernel": "1.3.0" }
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(src.join("frontend/main.js"), "export function mount() {}").unwrap();
    std::fs::write(src.join("frontend/dist/main.js"), "export function mount(el) { el.textContent = 'runtime-ok'; }").unwrap();

    let archive = PackageInstaller::pack(&src, &temp.path().join("out")).unwrap();

    let ws = temp.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let state = AppState::new().with_workspace_root(ws);
    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let res = client
        .post(format!("http://{addr}/api/packages/install"))
        .header("origin", format!("http://{addr}"))
        .json(&json!({ "path": archive, "consent": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);

    let list: serde_json::Value = client.get(format!("http://{addr}/api/plugins")).send().await.unwrap().json().await.unwrap();
    let item = list.as_array().unwrap().iter().find(|p| p["slug"] == "dprobe").expect("installed plugin listed");
    let bundle_url = item["bundle_url"].as_str().expect("bundle_url populated for prebuilt frontend/dist");
    assert_eq!(bundle_url, "/api/plugins/dprobe/frontend/dist/main.js");

    let bundle_res = client.get(format!("http://{addr}{bundle_url}")).send().await.unwrap();
    assert_eq!(bundle_res.status(), reqwest::StatusCode::OK);
    assert!(bundle_res.text().await.unwrap().contains("runtime-ok"));
}

#[tokio::test]
async fn test_packed_widget_install_lists_and_serves_prebuilt_frontend() {
    use dlabs_http::create_app;
    use dlabs_http::router::AppState;
    use dlabs_plugin_host::installer::PackageInstaller;
    use tokio::net::TcpListener;

    let temp = tempdir().unwrap();
    let src = temp.path().join("src-widget");
    std::fs::create_dir_all(src.join("frontend/dist")).unwrap();
    std::fs::write(
        src.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "slug": "wprobe",
            "name": "WProbe",
            "version": "1.0.0",
            "compat": { "min_kernel": "1.3.0" },
            "surfaces": [{ "id": "wprobe-rail", "kind": "rail", "order": 99 }]
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(src.join("frontend/main.js"), "export function mountSurface() {}").unwrap();
    std::fs::write(
        src.join("frontend/dist/main.js"),
        "export function mountSurface(id, el) { el.textContent = 'widget-ok:' + id; }",
    )
    .unwrap();

    let archive = PackageInstaller::pack(&src, &temp.path().join("out")).unwrap();

    let ws = temp.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let state = AppState::new().with_workspace_root(ws.clone());
    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let res = client
        .post(format!("http://{addr}/api/packages/install"))
        .header("origin", format!("http://{addr}"))
        .json(&json!({ "path": archive, "consent": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), reqwest::StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["type"], "widget");
    assert!(ws.join("widgets/WProbe/manifest.json").is_file());

    let list: serde_json::Value = client.get(format!("http://{addr}/api/widgets")).send().await.unwrap().json().await.unwrap();
    let item = list.as_array().unwrap().iter().find(|w| w["slug"] == "wprobe").expect("installed widget listed");
    let bundle_url = item["bundle_url"].as_str().expect("bundle_url populated for widget");
    assert_eq!(bundle_url, "/api/widgets/wprobe/frontend/dist/main.js");

    let bundle_res = client.get(format!("http://{addr}{bundle_url}")).send().await.unwrap();
    assert_eq!(bundle_res.status(), reqwest::StatusCode::OK);
    assert!(bundle_res.text().await.unwrap().contains("widget-ok:"));
}

/// A package's bundled storefront images are served by the core, image files only.
#[tokio::test]
async fn a_package_bundled_image_is_served_but_only_images() {
    use dlabs_http::create_app;
    use dlabs_http::router::AppState;
    use tokio::net::TcpListener;

    let temp = tempdir().unwrap();
    let dir = temp.path().join("plugins").join("DMarket");
    std::fs::create_dir_all(dir.join("public/images")).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        r#"{"slug": "dmarket", "name": "DMarket"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("public/images/logo.png"), b"png-bytes").unwrap();
    std::fs::write(dir.join("public/images/notes.txt"), b"text").unwrap();

    let state = AppState::new().with_workspace_root(temp.path().to_path_buf());
    let app = create_app(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let client = reqwest::Client::new();

    let res = client
        .get(format!("http://{addr}/api/plugins/dmarket/public/images/logo.png"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.bytes().await.unwrap().as_ref(), b"png-bytes");

    // A non-image and a traversal attempt never reach the filesystem.
    for path in ["notes.txt", "..%2Fmanifest.json", "logo.js"] {
        let res = client
            .get(format!("http://{addr}/api/plugins/dmarket/public/images/{path}"))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 404, "{path}");
    }

    // An unknown package is a 404, not an empty directory listing.
    let res = client
        .get(format!("http://{addr}/api/plugins/nope/public/images/logo.png"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
}
