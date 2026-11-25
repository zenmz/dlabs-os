#![allow(clippy::unwrap_used)]

use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_package_help() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let output = Command::new(binary)
        .arg("package")
        .arg("--help")
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Package Manager CLI"));
    assert!(stdout.contains("install <archive>"));
    assert!(stdout.contains("uninstall <slug>"));
    assert!(stdout.contains("pack <dir>"));
    assert!(stdout.contains("inspect <archive>"));
}

#[test]
fn test_cli_pack_inspect_install_and_uninstall() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let pkg_dir = temp.path().join("source_pkg");
    std::fs::create_dir_all(&pkg_dir).unwrap();

    let manifest = serde_json::json!({
        "slug": "clipkg",
        "name": "CLI Package",
        "version": "1.0.0",
        "backend": "CliPkg",
        "permissions": {
            "db": true,
            "http": ["api.example.com"]
        }
    });

    std::fs::write(
        pkg_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();

    let out_dir = temp.path().join("dist");
    std::fs::create_dir_all(&out_dir).unwrap();

    // 1. Pack package
    let pack_out = Command::new(binary)
        .args([
            "package",
            "pack",
            pkg_dir.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(pack_out.status.success());
    let archive_path = out_dir.join("clipkg-1.0.0.dlpkg");
    assert!(archive_path.exists());

    // 2. Inspect package
    let inspect_out = Command::new(binary)
        .args(["package", "inspect", archive_path.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(inspect_out.status.success());
    let inspect_str = String::from_utf8_lossy(&inspect_out.stdout);
    assert!(inspect_str.contains("Slug:          clipkg"));
    assert!(inspect_str.contains("Name:          CLI Package"));
    assert!(inspect_str.contains("api.example.com"));

    // 3. Install without consent (should fail because package requests network/db)
    let ws_dir = temp.path().join("workspace");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let install_no_consent = Command::new(binary)
        .args([
            "package",
            "install",
            archive_path.to_str().unwrap(),
            "--workspace",
            ws_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(!install_no_consent.status.success());
    let err_str = String::from_utf8_lossy(&install_no_consent.stderr);
    assert!(err_str.contains("Consent required"));

    // 4. Install with consent (should succeed)
    let install_with_consent = Command::new(binary)
        .args([
            "package",
            "install",
            archive_path.to_str().unwrap(),
            "--workspace",
            ws_dir.to_str().unwrap(),
            "--consent",
        ])
        .output()
        .unwrap();

    assert!(install_with_consent.status.success());
    let installed_dir = ws_dir.join("plugins").join("CliPkg");
    assert!(installed_dir.exists());
    assert!(installed_dir.join("manifest.json").exists());

    // 5. Uninstall with purge
    let uninstall_out = Command::new(binary)
        .args([
            "package",
            "uninstall",
            "clipkg",
            "--workspace",
            ws_dir.to_str().unwrap(),
            "--purge",
        ])
        .output()
        .unwrap();

    assert!(uninstall_out.status.success());
    assert!(!installed_dir.exists());
}
