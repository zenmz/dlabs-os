#![allow(clippy::unwrap_used)]

use dlabs_config::PackageRoots;
use dlabs_plugin_host::installer::{
    InstallOptions, PackageArchive, PackageError, PackageInstaller, PermissionDiff, compare_version,
};
use dlabs_plugin_host::permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use tempfile::tempdir;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[tokio::test]
async fn wasm_path_backend_installs_into_name_folder() {
    let temp = tempdir().unwrap();
    let workspace_root = temp.path();
    let src = temp.path().join("src");
    create_sample_package_dir(&src, "dproject", "DProject", "3.2.0", None, &[]);
    let manifest_path = src.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["backend"] = json!("server/backend.wasm");
    std::fs::write(&manifest_path, manifest.to_string()).unwrap();
    let archive = PackageInstaller::pack(&src, &temp.path().join("dist")).unwrap();

    let report = PackageInstaller::install(
        &archive,
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: true,
            consent_granted: true,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
        },
    )
    .await
    .unwrap();

    assert_eq!(report.folder_name, "DProject");
    assert!(workspace_root.join("plugins/DProject/server/backend.wasm").is_file());
}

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
        ..PackagePermissions::deny_all()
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
        ..PackagePermissions::deny_all()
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
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: false,
            consent_granted: false,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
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
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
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
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
        },
    )
    .await
    .unwrap();

    assert!(rep2.ok);
    assert_eq!(rep2.version, "0.2.0");
    assert!(rep2.was_upgrade);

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
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: false,
            consent_granted: true,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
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
        PackageRoots::single(workspace_root),
        InstallOptions {
            force: true,
            consent_granted: true,
            kernel_version: "1.3.0",
            packages_dir: &workspace_root.join("packages"),
        },
    )
    .await
    .unwrap();

    assert!(plugins_dir.join("Custom").exists());
    let data_dir = workspace_root.join("packages/custom");
    assert!(data_dir.exists());

    // Protected package test
    let prot_err =
        PackageInstaller::uninstall("dsystem", PackageRoots::single(workspace_root), &workspace_root.join("packages"), false).await;
    assert!(matches!(
        prot_err.unwrap_err(),
        PackageError::ProtectedPackage(_)
    ));

    // Uninstall with purge: removes folder and data
    let uninst = PackageInstaller::uninstall("custom", PackageRoots::single(workspace_root), &workspace_root.join("packages"), true)
        .await
        .unwrap();

    assert!(uninst.ok);
    assert!(uninst.data_purged);
    assert!(!plugins_dir.join("Custom").exists());
    assert!(!data_dir.exists());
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

fn sdk_package(dir: &std::path::Path, manifest: serde_json::Value) -> std::path::PathBuf {
    let path = dir.join(format!("probe-{}.dlpkg", uuid_like()));
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let options = SimpleFileOptions::default();
    let mut full = json!({ "slug": "zz-probe", "name": "Probe", "version": "1.0.0" });
    full.as_object_mut().unwrap().extend(manifest.as_object().unwrap().clone());
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(full.to_string().as_bytes()).unwrap();
    zip.start_file("frontend/main.js", options).unwrap();
    zip.start_file("frontend/dist/main.js", options).unwrap();
    zip.finish().unwrap();
    path
}

fn uuid_like() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

#[test]
fn incompatible_sdk_and_unknown_permissions_are_refused() {
    let temp = tempdir().unwrap();
    let kernel = dlabs_plugin_host::CURRENT_KERNEL_VERSION;

    let err = PackageInstaller::inspect(&sdk_package(temp.path(), json!({ "sdk": "^9.0" })), PackageRoots::single(temp.path()), kernel).unwrap_err();
    assert!(matches!(&err, PackageError::SdkIncompatible(m) if m.contains("^9.0") && m.contains(dlabs_plugin_host::sdk::SDK_VERSION)));

    let err = PackageInstaller::inspect(&sdk_package(temp.path(), json!({ "sdk": 1 })), PackageRoots::single(temp.path()), kernel).unwrap_err();
    assert!(matches!(err, PackageError::SdkIncompatible(_)));

    let manifest = json!({ "sdk": "^1.0", "permissions": ["p2p.docs", "made.up"] });
    let err = PackageInstaller::inspect(&sdk_package(temp.path(), manifest), PackageRoots::single(temp.path()), kernel).unwrap_err();
    assert!(matches!(&err, PackageError::SdkIncompatible(m) if m.contains("made.up")));
}

#[tokio::test]
async fn sdk_capabilities_need_consent_and_land_on_install() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    let kernel = dlabs_plugin_host::CURRENT_KERNEL_VERSION;
    let archive = sdk_package(temp.path(), json!({ "sdk": "^1.0", "permissions": ["p2p.contacts"] }));

    let (inspected, diff) = PackageInstaller::inspect(&archive, PackageRoots::single(&root), kernel).unwrap();
    assert_eq!(inspected.sdk.as_deref(), Some("^1.0"));
    assert_eq!(inspected.capabilities, vec!["p2p.contacts"]);
    assert!(inspected.permissions.process.is_empty());
    let item = diff.new_permissions.iter().find(|p| p.category == "sdk").unwrap();
    assert_eq!(item.detail, "p2p.contacts");
    assert_eq!(item.title, "Read your contacts");

    let opts = |consent| InstallOptions {
        force: false,
        consent_granted: consent,
        kernel_version: kernel,
        packages_dir: &root,
    };
    let refused = PackageInstaller::install(&archive, PackageRoots::single(&root), opts(false)).await.unwrap_err();
    assert!(matches!(refused, PackageError::ConsentRequired(_)));
    assert!(!root.join("plugins/Probe").exists());

    PackageInstaller::install(&archive, PackageRoots::single(&root), opts(true)).await.unwrap();
    assert!(root.join("plugins/Probe/manifest.json").is_file());

    // Re-asking for the same capability is not new; a further one is.
    let (_, same) = PackageInstaller::inspect(&archive, PackageRoots::single(&root), kernel).unwrap();
    assert!(!same.has_new_permissions);
    let wider = sdk_package(temp.path(), json!({ "sdk": "^1.0", "permissions": ["p2p.contacts", "p2p.docs"] }));
    let (_, diff) = PackageInstaller::inspect(&wider, PackageRoots::single(&root), kernel).unwrap();
    assert_eq!(diff.new_permissions.iter().map(|p| p.detail.as_str()).collect::<Vec<_>>(), ["p2p.docs"]);
}

#[test]
fn a_legacy_install_already_had_every_capability() {
    let temp = tempdir().unwrap();
    let installed = temp.path().join("plugins/Probe");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(installed.join("manifest.json"), json!({ "slug": "zz-probe" }).to_string()).unwrap();

    let archive = sdk_package(temp.path(), json!({ "sdk": "^1.0", "permissions": ["p2p.admin"] }));
    let (_, diff) = PackageInstaller::inspect(&archive, PackageRoots::single(temp.path()), dlabs_plugin_host::CURRENT_KERNEL_VERSION).unwrap();
    assert!(!diff.has_new_permissions);
    assert_eq!(diff.all_permissions.len(), 1);
}

fn write_manifest(dir: &std::path::Path, manifest: &serde_json::Value) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}

fn split_opts(packages_dir: &std::path::Path) -> InstallOptions<'_> {
    InstallOptions {
        force: true,
        consent_granted: true,
        kernel_version: dlabs_plugin_host::CURRENT_KERNEL_VERSION,
        packages_dir,
    }
}

#[tokio::test]
async fn split_roots_install_into_the_writable_root_and_keep_built_ins() {
    let temp = tempdir().unwrap();
    let bundle = temp.path().join("bundle");
    let installed = temp.path().join("data/workspace");
    let data = temp.path().join("data/packages");
    write_manifest(&bundle.join("plugins/DShipped"), &json!({ "slug": "zz-shipped", "name": "DShipped", "version": "1.0.0" }));
    let roots = PackageRoots::new(&bundle, &installed);

    let archive = sdk_package(temp.path(), json!({}));
    let report = PackageInstaller::install(&archive, roots, split_opts(&data)).await.unwrap();
    assert!(installed.join("plugins/Probe/manifest.json").is_file());
    assert!(!bundle.join("plugins/Probe").exists(), "the bundle stays untouched");
    assert!(!report.was_upgrade);
    assert!(PackageInstaller::find_installed_manifest(roots, "zz-probe").is_some(), "installed root is scanned too");

    let clash = sdk_package(temp.path(), json!({ "slug": "zz-shipped" }));
    let err = PackageInstaller::install(&clash, roots, split_opts(&data)).await.unwrap_err();
    assert!(matches!(&err, PackageError::BuiltinPackage(slug) if slug == "zz-shipped"));
    let kept = std::fs::read_to_string(installed.join("plugins/Probe/manifest.json")).unwrap();
    assert!(kept.contains("zz-probe"), "a refused install writes nothing");

    let err = PackageInstaller::uninstall("zz-shipped", roots, &data, false).await.unwrap_err();
    assert!(matches!(err, PackageError::ProtectedPackage(_)));
    assert!(bundle.join("plugins/DShipped/manifest.json").is_file());

    let removed = PackageInstaller::uninstall("zz-probe", roots, &data, false).await.unwrap();
    assert_eq!(removed.folder_name, "Probe");
    assert!(!installed.join("plugins/Probe").exists());
}

#[tokio::test]
async fn shared_root_refuses_replacing_a_protected_package() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    write_manifest(&root.join("widgets/Guard"), &json!({ "slug": "zz-guard", "name": "Guard", "version": "1.0.0", "protected": true }));
    write_manifest(&root.join("plugins/Clone"), &json!({ "slug": "zz-clone", "name": "Clone", "version": "1.0.0" }));
    let roots = PackageRoots::single(&root);
    let data = temp.path().join("packages");

    let clash = sdk_package(temp.path(), json!({ "slug": "zz-guard" }));
    let err = PackageInstaller::install(&clash, roots, split_opts(&data)).await.unwrap_err();
    assert!(matches!(err, PackageError::BuiltinPackage(_)));
    let err = PackageInstaller::uninstall("zz-guard", roots, &data, false).await.unwrap_err();
    assert!(matches!(err, PackageError::ProtectedPackage(_)));

    let upgrade = sdk_package(temp.path(), json!({ "slug": "zz-clone", "name": "Clone", "version": "1.1.0" }));
    let report = PackageInstaller::install(&upgrade, roots, split_opts(&data)).await.unwrap();
    assert!(report.was_upgrade, "an unprotected package in a dev checkout still upgrades in place");
}

#[tokio::test]
async fn pack_and_install_require_prebuilt_frontend_dist() {
    let temp = tempdir().unwrap();
    let src = temp.path().join("src-unbuilt");
    std::fs::create_dir_all(src.join("frontend")).unwrap();
    std::fs::write(src.join("manifest.json"), json!({ "slug": "zz-unbuilt", "name": "Unbuilt", "version": "1.0.0" }).to_string()).unwrap();
    std::fs::write(src.join("frontend/main.js"), "export function mount() {}").unwrap();

    let err = PackageInstaller::pack(&src, &temp.path().join("out")).unwrap_err();
    assert!(matches!(err, PackageError::InvalidPackage(ref msg) if msg.contains("frontend/dist/main.js")));

    // Raw archive built without prebuilt dist must also be refused by open/inspect/install.
    let bad_zip = temp.path().join("unbuilt.dlpkg");
    let mut zip = ZipWriter::new(File::create(&bad_zip).unwrap());
    let options = SimpleFileOptions::default();
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(json!({ "slug": "zz-unbuilt", "name": "Unbuilt", "version": "1.0.0" }).to_string().as_bytes()).unwrap();
    zip.start_file("frontend/main.js", options).unwrap();
    zip.write_all(b"export function mount() {}").unwrap();
    zip.finish().unwrap();
    assert!(matches!(PackageArchive::open(&bad_zip).unwrap_err(), PackageError::InvalidPackage(_)));

    // build_frontend_if_missing builds frontend/dist/main.js via workspace Vite builder before pack.
    let built = PackageInstaller::build_frontend_if_missing(&src, Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))).unwrap();
    assert!(built);
    assert!(src.join("frontend/dist/main.js").is_file());
    let packed = PackageInstaller::pack(&src, &temp.path().join("out")).unwrap();
    let report = PackageInstaller::install(&packed, PackageRoots::single(temp.path()), split_opts(&temp.path().join("pkg-data"))).await.unwrap();
    assert!(report.ok);
    assert!(temp.path().join("plugins/Unbuilt/frontend/dist/main.js").is_file());
    assert!(!PackageInstaller::build_frontend_if_missing(&src, Some(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))).unwrap());
}

#[tokio::test]
async fn consent_required_for_every_server_and_top_level_permission_kind() {
    let temp = tempdir().unwrap();
    let kernel = dlabs_plugin_host::CURRENT_KERNEL_VERSION;

    let cases = [
        ("db", json!({ "db": true }), "database"),
        ("kv", json!({ "kv": true }), "kv"),
        ("settings", json!({ "settings": ["locale"] }), "settings"),
        ("log", json!({ "log": true }), "log"),
        ("i18n", json!({ "i18n": true }), "i18n"),
        ("files", json!({ "files": [{ "scope": "projects", "access": "read" }] }), "files"),
        ("secrets", json!({ "secrets": ["encrypt"] }), "secrets"),
        ("process", json!({ "process": [{ "program": "git", "args": ["status"] }] }), "process"),
        ("http_list", json!({ "http": ["api.example.com"] }), "http"),
        ("http_outbound", json!({ "http": { "outbound": ["http://127.0.0.1:3050"] } }), "http"),
        ("realtime", json!({ "realtime": ["dmarket-orders"] }), "realtime"),
        ("bus", json!({ "bus": true }), "bus"),
        ("p2p_bool", json!({ "p2p": true }), "p2p"),
        ("p2p_object", json!({ "p2p": { "mailboxes": ["dchat", "dnode"] } }), "p2p"),
        ("p2p_feeds", json!({ "p2p": { "feeds": ["dmarket-catalog"] } }), "p2p"),
        ("licensing", json!({ "licensing": true }), "licensing"),
        ("core", json!({ "core": true }), "core"),
        ("packages_list", json!({ "packages": ["dcode"] }), "packages"),
        ("packages_bool", json!({ "packages": true }), "packages"),
        ("events", json!({ "events": ["dmarket.*"] }), "events"),
        ("manage_packages", json!({ "manage_packages": true }), "packages"),
        ("keyvault", json!({ "keyvault": ["buyer"] }), "keyvault"),
    ];

    for (label, perm_obj, expected_category) in cases {
        for use_server_block in [true, false] {
            let ws = temp.path().join(format!("ws-{label}-{use_server_block}"));
            let pkg_data = ws.join("packages");
            let manifest = if use_server_block {
                json!({
                    "slug": "zz-probe",
                    "name": "Probe",
                    "server": { "entry": "server/backend.wasm", "permissions": perm_obj.clone() }
                })
            } else {
                json!({ "permissions": perm_obj.clone() })
            };

            // 1. Fresh install without consent must fail with ConsentRequired and report expected category.
            let fresh = sdk_package(temp.path(), manifest.clone());
            let err = PackageInstaller::install(
                &fresh,
                PackageRoots::single(&ws),
                InstallOptions {
                    force: false,
                    consent_granted: false,
                    kernel_version: kernel,
                    packages_dir: &pkg_data,
                },
            )
            .await
            .expect_err(label);
            match err {
                PackageError::ConsentRequired(diff) => {
                    assert!(diff.has_new_permissions, "{label} missing has_new_permissions");
                    assert!(
                        diff.new_permissions.iter().any(|p| p.category == expected_category),
                        "{label}: expected category '{expected_category}' in {:?}",
                        diff.new_permissions
                    );
                }
                other => panic!("{label}: expected ConsentRequired, got {other:?}"),
            }

            // 2. Installing baseline with zero host permissions then upgrading to add perm_obj must require consent.
            let empty_ws = temp.path().join(format!("up-{label}-{use_server_block}"));
            let base = sdk_package(temp.path(), json!({}));
            PackageInstaller::install(
                &base,
                PackageRoots::single(&empty_ws),
                InstallOptions {
                    force: false,
                    consent_granted: false,
                    kernel_version: kernel,
                    packages_dir: &empty_ws.join("packages"),
                },
            )
            .await
            .unwrap();
            let upgrade_err = PackageInstaller::install(
                &fresh,
                PackageRoots::single(&empty_ws),
                InstallOptions {
                    force: false,
                    consent_granted: false,
                    kernel_version: kernel,
                    packages_dir: &empty_ws.join("packages"),
                },
            )
            .await
            .expect_err(label);
            assert!(
                matches!(upgrade_err, PackageError::ConsentRequired(ref d) if d.has_new_permissions),
                "upgrade adding {label} (server_block={use_server_block}) skipped consent"
            );

            // 3. Re-inspecting after consenting finds zero new permissions.
            PackageInstaller::install(
                &fresh,
                PackageRoots::single(&empty_ws),
                InstallOptions {
                    force: false,
                    consent_granted: true,
                    kernel_version: kernel,
                    packages_dir: &empty_ws.join("packages"),
                },
            )
            .await
            .unwrap();
            let (_, same_diff) = PackageInstaller::inspect(&fresh, PackageRoots::single(&empty_ws), kernel).unwrap();
            assert!(!same_diff.has_new_permissions, "re-inspect {label} should not ask consent again");
        }
    }

    // Adding an extra mailbox app to an existing p2p object permission also requires consent.
    let ws = temp.path().join("ws-p2p-expand");
    let v1 = sdk_package(temp.path(), json!({ "server": { "permissions": { "p2p": { "mailboxes": ["dchat"] } } } }));
    let v2 = sdk_package(temp.path(), json!({ "server": { "permissions": { "p2p": { "mailboxes": ["dchat", "dnode"] } } } }));
    PackageInstaller::install(&v1, PackageRoots::single(&ws), split_opts(&ws.join("packages"))).await.unwrap();
    let err = PackageInstaller::install(
        &v2,
        PackageRoots::single(&ws),
        InstallOptions {
            force: false,
            consent_granted: false,
            kernel_version: kernel,
            packages_dir: &ws.join("packages"),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err, PackageError::ConsentRequired(ref d) if d.new_permissions.iter().any(|p| p.detail.contains("dnode"))));
}

#[tokio::test]
async fn malformed_permissions_fail_install_instead_of_defaulting() {
    let temp = tempdir().unwrap();

    for bad_manifest in [
        json!({ "server": { "permissions": "all" } }),
        json!({ "server": { "permissions": { "p2p": 123 } } }),
        json!({ "server": { "permissions": { "p2p": { "mailboxes": "dchat" } } } }),
        json!({ "permissions": { "db": "yes" } }),
        json!({ "permissions": { "files": ["projects"] } }),
        json!({ "permissions": { "keyvault": true } }),
        json!({ "permissions": { "made_up_permission": true } }),
    ] {
        let archive = sdk_package(temp.path(), bad_manifest.clone());
        let open_err = PackageArchive::open(&archive).unwrap_err();
        assert!(matches!(open_err, PackageError::InvalidPackage(_)), "expected parse failure for {bad_manifest}");
        let install_err = PackageInstaller::install(
            &archive,
            PackageRoots::single(temp.path()),
            split_opts(&temp.path().join("packages")),
        )
        .await
        .unwrap_err();
        assert!(matches!(install_err, PackageError::InvalidPackage(_)));
    }
}

#[tokio::test]
async fn install_refuses_a_folder_that_holds_another_or_a_protected_package() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    let installed = temp.path().join("installed");
    let roots = PackageRoots::new(&root, &installed);
    let data = temp.path().join("packages");

    // `d-market` folds onto `DMarket`: --force must not replace a protected package through the folded name.
    write_manifest(&installed.join("plugins/DMarket"), &json!({ "slug": "dmarket", "name": "DMarket", "version": "1.0.0", "protected": true }));
    let clash = sdk_package(temp.path(), json!({ "slug": "d-market", "name": "DMarket", "version": "2.0.0", "backend": "DMarket" }));
    let err = PackageInstaller::install(&clash, roots, split_opts(&data)).await.unwrap_err();
    assert!(
        matches!(&err, PackageError::FolderOwnedByOther { folder, installed_slug, slug } if folder == "DMarket" && installed_slug == "dmarket" && slug == "d-market"),
        "unexpected error: {err}"
    );
    let kept: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(installed.join("plugins/DMarket/manifest.json")).unwrap()).unwrap();
    assert_eq!(kept["slug"], "dmarket");
    assert_eq!(kept["version"], "1.0.0");

    // Same slug, same folder, but protected: still refused.
    let upgrade = sdk_package(temp.path(), json!({ "slug": "dmarket", "name": "DMarket", "version": "1.0.1", "backend": "DMarket" }));
    let err = PackageInstaller::install(&upgrade, roots, split_opts(&data)).await.unwrap_err();
    assert!(matches!(err, PackageError::FolderOwnedByOther { .. }), "a protected package refuses replacement, got: {err}");
}

#[tokio::test]
async fn install_refuses_a_folder_owned_by_a_different_slug() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("repo");
    let installed = temp.path().join("installed");
    let roots = PackageRoots::new(&root, &installed);
    let data = temp.path().join("packages");

    write_manifest(&installed.join("plugins/Store"), &json!({ "slug": "other-store", "name": "Store", "version": "1.0.0" }));
    let stray = sdk_package(temp.path(), json!({ "slug": "stray", "name": "Stray", "version": "1.0.0", "backend": "Store" }));
    let err = PackageInstaller::install(&stray, roots, split_opts(&data)).await.unwrap_err();
    assert!(matches!(err, PackageError::FolderOwnedByOther { .. }), "unexpected error: {err}");
    let kept: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(installed.join("plugins/Store/manifest.json")).unwrap()).unwrap();
    assert_eq!(kept["slug"], "other-store");
}

#[tokio::test]
async fn pack_includes_public_storefront_images() {
    let temp = tempdir().unwrap();
    let src = temp.path().join("src-storefront");
    create_sample_package_dir(&src, "storefront", "Storefront", "1.0.0", None, &[]);
    let manifest_path = src.join("manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&manifest_path).unwrap()).unwrap();
    manifest["storefront"] = json!({
        "banner": "public/images/banner.jpg",
        "screenshots": ["public/images/preview.svg"]
    });
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    std::fs::create_dir_all(src.join("public/images")).unwrap();
    std::fs::write(src.join("public/images/banner.jpg"), b"\xff\xd8\xff\xe0jpeg").unwrap();
    std::fs::write(src.join("public/images/preview.svg"), b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();

    let archive = PackageInstaller::pack(&src, &temp.path().join("dist")).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&archive).unwrap()).unwrap();
    for name in ["public/images/banner.jpg", "public/images/preview.svg"] {
        assert!(zip.by_name(name).is_ok(), "{name} must be inside the .dlpkg");
    }

    let report = PackageInstaller::install(
        &archive,
        PackageRoots::single(temp.path()),
        split_opts(&temp.path().join("data")),
    )
    .await
    .unwrap();
    assert!(report.ok);
    let installed = temp.path().join("plugins").join(&report.folder_name);
    for name in ["public/images/banner.jpg", "public/images/preview.svg"] {
        assert!(installed.join(name).is_file(), "{name} must be installed with the package");
    }
}
