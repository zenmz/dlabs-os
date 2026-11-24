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
    use dlabs_legacy::LegacyForwarder;
    use dlabs_legacy::ownership::OwnershipMap;
    use std::sync::Arc;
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

    let forwarder = Arc::new(LegacyForwarder::new(5757));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state = AppState::new(forwarder, ownership, 5757, Vec::new())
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
    use dlabs_legacy::LegacyForwarder;
    use dlabs_legacy::ownership::OwnershipMap;
    use dlabs_plugin_host::installer::PackageInstaller;
    use std::sync::Arc;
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

    let forwarder = Arc::new(LegacyForwarder::new(5758));
    let ownership = Arc::new(OwnershipMap::default_embedded());
    let state =
        AppState::new(forwarder, ownership, 5758, Vec::new()).with_workspace_root(ws_dir.clone());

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
