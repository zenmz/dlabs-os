#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cargo_dlabs_workflow() {
    let cargo_dlabs = env!("CARGO_BIN_EXE_cargo-dlabs");
    let temp_dir = tempdir().expect("failed to create temp dir");
    let project_dir = temp_dir.path().join("myplugin");

    // 1. cargo-dlabs new myplugin --target-dir <path>
    let status = Command::new(cargo_dlabs)
        .arg("new")
        .arg("myplugin")
        .arg("--target-dir")
        .arg(&project_dir)
        .status()
        .expect("failed to execute cargo-dlabs new");
    assert!(status.success(), "cargo-dlabs new failed");

    // Verify scaffolded files
    assert!(project_dir.join("manifest.json").exists());
    assert!(project_dir.join("Cargo.toml").exists());
    assert!(project_dir.join("src").join("lib.rs").exists());
    assert!(
        project_dir
            .join("server")
            .join("migrations")
            .join("001_init.sql")
            .exists()
    );

    // 2. cargo test within the scaffolded plugin directory
    let status = Command::new("cargo")
        .arg("test")
        .current_dir(&project_dir)
        .status()
        .expect("failed to execute cargo test");
    assert!(status.success(), "cargo test failed in scaffolded plugin");

    // 3. cargo-dlabs pack
    let status = Command::new(cargo_dlabs)
        .arg("pack")
        .current_dir(&project_dir)
        .status()
        .expect("failed to execute cargo-dlabs pack");
    assert!(status.success(), "cargo-dlabs pack failed");

    // Verify .dlpkg archive
    let dlpkg_path = project_dir.join("myplugin-0.1.0.dlpkg");
    assert!(dlpkg_path.exists(), "dlpkg archive was not created");

    let file = File::open(&dlpkg_path).expect("failed to open dlpkg");
    let mut zip = zip::ZipArchive::new(file).expect("failed to parse zip archive");
    assert!(
        zip.by_name("manifest.json").is_ok(),
        "manifest.json missing in dlpkg"
    );
    assert!(
        zip.by_name("server/migrations/001_init.sql").is_ok(),
        "migrations missing in dlpkg"
    );
}
