#![allow(clippy::unwrap_used)]

use dlabs_events::{EventBus, PluginChanged};
use dlabs_plugin_host::installer::{
    InstallOptions, PackageArchive, PackageError, PackageInstaller, PermissionDiff, compare_version,
};
use dlabs_plugin_host::permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::sync::Arc;
use tempfile::tempdir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn create_sample_package_dir(
    dir: &std::path::Path,
    slug: &str,
    name: &str,
    version: &str,
    min_kernel: Option<&str>,
    migrations: &[(&str, &str)],
) {
    let manifest = json!({
        "slug": slug,
        "name": name,
        "backend": format!("{}{}", slug[..1].to_uppercase(), &slug[1..]),
        "version": version,
        "compat": {
            "min_kernel": min_kernel.unwrap_or("1.2.0")
        },
        "permissions": {
            "db": true,
            "process": [{ "program": "git", "args": "any" }],
            "files": [{ "scope": "projects", "access": "read-write" }],
            "http": ["api.example.com"]
        }
    });

    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("README.md"), "# Sample Package").unwrap();

    let server_dir = dir.join("server");
    std::fs::create_dir_all(&server_dir).unwrap();
    // Valid wasm header: \0asm\1\0\0\0
    std::fs::write(server_dir.join("backend.wasm"), b"\0asm\x01\0\0\0").unwrap();

    if !migrations.is_empty() {
        let mig_dir = server_dir.join("migrations");
        std::fs::create_dir_all(&mig_dir).unwrap();
        for (name, sql) in migrations {
            std::fs::write(mig_dir.join(name), sql).unwrap();
        }
    }

    let frontend_dist = dir.join("frontend").join("dist");
    std::fs::create_dir_all(&frontend_dist).unwrap();
    std::fs::write(frontend_dist.join("main.js"), "console.log('test');").unwrap();
}

#[tokio::test]
async fn test_pack_and_inspect_package() {
    let temp = tempdir().unwrap();
    let src_dir = temp.path().join("src_pkg");
    create_sample_package_dir(
        &src_dir,
        "mytest",
        "My Test",
        "1.0.0",
        Some("1.3.0"),
        &[(
            "001_initial.sql",
            "CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT);",
        )],
    );

    let out_dir = temp.path().join("dist");
    let archive_path = PackageInstaller::pack(&src_dir, &out_dir).unwrap();
    assert!(archive_path.exists());
    assert_eq!(
        archive_path.file_name().unwrap().to_str().unwrap(),
        "mytest-1.0.0.dlpkg"
    );

    let archive = PackageArchive::open(&archive_path).unwrap();
    assert_eq!(archive.slug, "mytest");
    assert_eq!(archive.name, "My Test");
    assert_eq!(archive.version, "1.0.0");
    assert_eq!(archive.min_kernel, Some("1.3.0".to_string()));
    assert!(!archive.artifact_hash.is_empty());
    assert!(!archive.manifest_hash.is_empty());

    // WIT and compat
    assert!(archive.verify_wit().is_ok());
    assert!(archive.verify_compat("1.3.0").is_ok());
    assert!(archive.verify_compat("1.4.0").is_ok());

    let old_compat = archive.verify_compat("1.2.0");
    assert!(old_compat.is_err());
    assert!(matches!(
        old_compat.unwrap_err(),
        PackageError::KernelIncompatible(_)
    ));
}

#[test]
fn test_version_comparison_helper() {
    assert_eq!(
        compare_version("1.3.0", "1.2.0"),
        std::cmp::Ordering::Greater
    );
    assert_eq!(compare_version("1.3.0", "1.3.0"), std::cmp::Ordering::Equal);
    assert_eq!(compare_version("1.2.0", "1.3.0"), std::cmp::Ordering::Less);
    assert_eq!(
        compare_version("1.10.0", "1.9.0"),
        std::cmp::Ordering::Greater
    );
}

#[test]
fn test_permission_diffing() {
    let req = PackagePermissions {
        db: true,
        process: vec![ProcessPermission {
            program: "docker".to_string(),
            args: ProcessArgs::Any,
        }],
        files: vec![FileScopePermission {
            scope: "projects".to_string(),
            access: FileAccess::ReadWrite,
        }],
        http: ["api.github.com".to_string()].into_iter().collect(),
        ..PackagePermissions::default()
    };

    // First install: all requested permissions are new
    let diff = PermissionDiff::diff(None, &req);
    assert!(diff.has_new_permissions);
    assert_eq!(diff.new_permissions.len(), 4);

    // Same permissions: no new permissions
    let diff_same = PermissionDiff::diff(Some(&req), &req);
    assert!(!diff_same.has_new_permissions);
    assert!(diff_same.new_permissions.is_empty());

    // Upgraded process args from Specific to Any: is new
    let installed = PackagePermissions {
        db: true,
        process: vec![ProcessPermission {
            program: "docker".to_string(),
            args: ProcessArgs::List(vec!["ps".to_string()]),
        }],
        files: vec![FileScopePermission {
            scope: "projects".to_string(),
            access: FileAccess::ReadWrite,
        }],
        http: ["api.github.com".to_string()].into_iter().collect(),
        ..PackagePermissions::default()
    };
    let diff_elevated = PermissionDiff::diff(Some(&installed), &req);
    assert!(diff_elevated.has_new_permissions);
    assert_eq!(diff_elevated.new_permissions.len(), 1);
    assert_eq!(diff_elevated.new_permissions[0].category, "process");
}

#[tokio::test]
async fn test_atomic_install_upgrade_and_rollback() {
    let temp = tempdir().unwrap();
    let workspace_root = temp.path();
    let plugins_dir = workspace_root.join("plugins");
    std::fs::create_dir_all(&plugins_dir).unwrap();

    let event_bus = Arc::new(EventBus::new(100));
    let mut rx = event_bus.subscribe::<PluginChanged>().await;

    // 1. Pack v1
    let src_v1 = temp.path().join("src_v1");
    create_sample_package_dir(
        &src_v1,
        "dnote",
        "DNote",
        "0.1.0",
        Some("1.2.0"),
        &[(
            "001_initial.sql",
            "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT);",
        )],
    );
    let out_dir = temp.path().join("dist");
    let v1_archive = PackageInstaller::pack(&src_v1, &out_dir).unwrap();

    // Try installing without consent -> must fail with ConsentRequired
    let consent_err = PackageInstaller::install(
        &v1_archive,
        workspace_root,
        InstallOptions {
            force: false,
            consent_granted: false,
            kernel_version: "1.3.0",
            event_bus: Some(&event_bus),
        },
    )
    .await;
    assert!(matches!(
        consent_err.unwrap_err(),
        PackageError::ConsentRequired(_)
    ));

    // Install with consent -> succeeds
    let rep1 = PackageInstaller::install(
        &v1_archive,
        workspace_root,
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            event_bus: Some(&event_bus),
        },
    )
    .await
    .unwrap();

    assert!(rep1.ok);
    assert_eq!(rep1.slug, "dnote");
    assert_eq!(rep1.folder_name, "Dnote");
    assert!(!rep1.was_upgrade);

    let installed_dir = plugins_dir.join("Dnote");
    assert!(installed_dir.join("manifest.json").exists());
    assert!(installed_dir.join("frontend/dist/main.js").exists());

    // Verify sqlite database was created and migrated
    let db_path = workspace_root.join("packages/dnote/data.sqlite");
    assert!(db_path.exists());

    // Verify event received
    let ev1 = rx.recv().await.unwrap();
    assert_eq!(ev1.plugin_id, "dnote");
    assert_eq!(ev1.action, "installed");

    // 2. Upgrade to v2
    let src_v2 = temp.path().join("src_v2");
    create_sample_package_dir(
        &src_v2,
        "dnote",
        "DNote",
        "0.2.0",
        Some("1.2.0"),
        &[
            (
                "001_initial.sql",
                "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT);",
            ),
            (
                "002_tags.sql",
                "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT);",
            ),
        ],
    );
    let v2_archive = PackageInstaller::pack(&src_v2, &out_dir).unwrap();

    let rep2 = PackageInstaller::install(
        &v2_archive,
        workspace_root,
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            event_bus: Some(&event_bus),
        },
    )
    .await
    .unwrap();

    assert!(rep2.ok);
    assert_eq!(rep2.version, "0.2.0");
    assert!(rep2.was_upgrade);

    let ev2 = rx.recv().await.unwrap();
    assert_eq!(ev2.plugin_id, "dnote");
    assert_eq!(ev2.action, "updated");

    // 3. Rollback test with bad migration
    let src_v3_bad = temp.path().join("src_v3_bad");
    create_sample_package_dir(
        &src_v3_bad,
        "dnote",
        "DNote",
        "0.3.0",
        Some("1.2.0"),
        &[
            (
                "001_initial.sql",
                "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT);",
            ),
            (
                "002_tags.sql",
                "CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT);",
            ),
            ("003_bad.sql", "INVALID SYNTAX TABLE FOOBAR !!!;"),
        ],
    );
    let v3_archive = PackageInstaller::pack(&src_v3_bad, &out_dir).unwrap();

    let rep3_err = PackageInstaller::install(
        &v3_archive,
        workspace_root,
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            event_bus: Some(&event_bus),
        },
    )
    .await;

    assert!(rep3_err.is_err());
    assert!(matches!(
        rep3_err.unwrap_err(),
        PackageError::MigrationFailed(_)
    ));

    // Verify target directory rolled back to v2.0
    let rolled_back_manifest =
        std::fs::read_to_string(installed_dir.join("manifest.json")).unwrap();
    assert!(rolled_back_manifest.contains("\"version\": \"0.2.0\""));
}

#[tokio::test]
async fn test_uninstall_and_purge() {
    let temp = tempdir().unwrap();
    let workspace_root = temp.path();
    let plugins_dir = workspace_root.join("plugins");
    std::fs::create_dir_all(&plugins_dir).unwrap();

    let event_bus = Arc::new(EventBus::new(100));
    let mut rx = event_bus.subscribe::<PluginChanged>().await;

    let src = temp.path().join("src");
    create_sample_package_dir(
        &src,
        "custom",
        "Custom App",
        "1.0.0",
        None,
        &[("001_initial.sql", "CREATE TABLE logs (id INTEGER);")],
    );
    let out = temp.path().join("dist");
    let archive = PackageInstaller::pack(&src, &out).unwrap();

    PackageInstaller::install(
        &archive,
        workspace_root,
        InstallOptions {
            force: true,
            consent_granted: true,
            kernel_version: "1.3.0",
            event_bus: Some(&event_bus),
        },
    )
    .await
    .unwrap();

    // Consume install event
    let ev_install = rx.recv().await.unwrap();
    assert_eq!(ev_install.action, "installed");

    assert!(plugins_dir.join("Custom").exists());
    let data_dir = workspace_root.join("packages/custom");
    assert!(data_dir.exists());

    // Protected package test
    let prot_err =
        PackageInstaller::uninstall("dsystem", workspace_root, false, Some(&event_bus)).await;
    assert!(matches!(
        prot_err.unwrap_err(),
        PackageError::ProtectedPackage(_)
    ));

    // Uninstall with purge: removes folder and data
    let uninst = PackageInstaller::uninstall("custom", workspace_root, true, Some(&event_bus))
        .await
        .unwrap();

    assert!(uninst.ok);
    assert!(uninst.data_purged);
    assert!(!plugins_dir.join("Custom").exists());
    assert!(!data_dir.exists());

    // Verify uninstalled event
    let ev = rx.recv().await.unwrap();
    assert_eq!(ev.plugin_id, "custom");
    assert_eq!(ev.action, "uninstalled");
}

#[tokio::test]
async fn test_path_traversal_rejection() {
    let temp = tempdir().unwrap();
    let bad_zip_path = temp.path().join("evil.dlpkg");

    let file = File::create(&bad_zip_path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();

    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(br#"{"slug":"evil","name":"Evil","version":"1.0.0"}"#)
        .unwrap();

    zip.start_file("../evil.txt", options).unwrap();
    zip.write_all(b"evil content").unwrap();
    zip.finish().unwrap();

    let res = PackageArchive::open(&bad_zip_path);
    assert!(res.is_err());
    assert!(matches!(res.unwrap_err(), PackageError::PathTraversal(_)));
}
