#![allow(clippy::unwrap_used)]

use dlabs_http::packages::manifest::{scan_manifests_in_dir, PackageManifest};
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
    assert_eq!(manifest.api_base.as_deref(), Some("/api/plugins/dcode-server"));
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
