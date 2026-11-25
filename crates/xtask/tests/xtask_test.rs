#![allow(clippy::unwrap_used)]

use std::error::Error;
use std::process::Command;

#[test]
fn test_xtask_help() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("--help")
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS xtask runner"));
    assert!(stdout.contains("dev-legacy-env"));
    assert!(stdout.contains("setup-dev-worktree"));
    assert!(stdout.contains("generate-updater-keys"));
    assert!(stdout.contains("release"));
    assert!(stdout.contains("dump-schema"));
    Ok(())
}

#[test]
fn test_xtask_dump_schema_help() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["dump-schema", "--help"])
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("cargo xtask dump-schema"));
    assert!(stdout.contains("--output"));
    assert!(stdout.contains("--php"));
    Ok(())
}

#[test]
fn test_xtask_release_dry_run() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["release", "--dry-run"])
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Release Builder"));
    assert!(stdout.contains("blocked: owner credentials"));
    assert!(stdout.contains("cargo tauri build"));
    assert!(stdout.contains("Dry run completed successfully."));
    Ok(())
}

#[test]
fn test_xtask_generate_updater_keys_help() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["generate-updater-keys", "--help"])
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("cargo xtask generate-updater-keys"));
    assert!(stdout.contains("--out"));
    assert!(stdout.contains("--password"));
    Ok(())
}

#[test]
fn test_xtask_core_bundle_lifecycle_and_inspect() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let bundle_file = temp.path().join("bundle.tar.gz");
    std::fs::write(&bundle_file, b"MOCK_BUNDLE_CONTENT_FOR_TEST\n")?;

    // 1. Inspect
    let output_insp = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["core-bundle-inspect", bundle_file.to_str().unwrap(), "--json"])
        .output()?;
    assert!(output_insp.status.success());
    let val: serde_json::Value = serde_json::from_slice(&output_insp.stdout)?;
    assert_eq!(val["status"], "valid");

    // 2. Sign
    let output_sign = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["core-bundle-sign", bundle_file.to_str().unwrap()])
        .output()?;
    assert!(output_sign.status.success());
    assert!(bundle_file.with_extension("sig").exists());

    // 3. Verify
    let output_ver = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["core-bundle-verify", bundle_file.to_str().unwrap()])
        .output()?;
    assert!(output_ver.status.success());
    let stdout_ver = String::from_utf8_lossy(&output_ver.stdout);
    assert!(stdout_ver.contains("Artifact verification successful"));

    Ok(())
}

#[test]
fn test_xtask_prune_noncore_dry_run() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["prune-noncore", "--dry-run"])
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Pruning Non-Core Packages from Source Tree"));
    assert!(stdout.contains("(dry-run: no packages were deleted)"));
    Ok(())
}

#[test]
fn test_xtask_update_manifest() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let artifacts_dir = temp.path().join("artefak");
    std::fs::create_dir_all(&artifacts_dir)?;

    // Create mock desktop and server artifacts
    std::fs::write(artifacts_dir.join("DLabsOS_0.1.0_aarch64.dmg"), b"MOCK_MACOS_DMG")?;
    std::fs::write(artifacts_dir.join("DLabsOS_0.1.0_amd64.AppImage.tar.gz"), b"MOCK_LINUX_APPIMAGE")?;
    std::fs::write(artifacts_dir.join("DLabsOS_0.1.0_x64-setup.nsis.zip"), b"MOCK_WINDOWS_ZIP")?;
    std::fs::write(artifacts_dir.join("dlabs-server-0.1.0-linux-amd64.tar.gz"), b"MOCK_SERVER_AMD64")?;
    std::fs::write(artifacts_dir.join("dlabs-server-0.1.0-linux-arm64.tar.gz"), b"MOCK_SERVER_ARM64")?;

    let out_manifest = artifacts_dir.join("stable.json");

    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "update-manifest",
            "--version", "0.1.0",
            "--channel", "stable",
            "--artifacts-dir", artifacts_dir.to_str().unwrap(),
            "--out", out_manifest.to_str().unwrap(),
        ])
        .output()?;

    assert!(output.status.success());
    assert!(out_manifest.exists());
    assert!(artifacts_dir.join("latest.json").exists());

    let val: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&out_manifest)?)?;
    assert_eq!(val["version"], "v0.1.0");
    assert!(val["platforms"]["darwin-aarch64"]["url"].as_str().unwrap().contains("DLabsOS_0.1.0_aarch64.dmg"));
    assert!(val["platforms"]["linux-x86_64"]["url"].as_str().unwrap().contains("AppImage"));
    assert!(val["platforms"]["windows-x86_64"]["url"].as_str().unwrap().contains("nsis"));
    assert!(val["server"]["linux-x86_64"]["sha256"].as_str().is_some());
    assert!(val["server"]["linux-aarch64"]["sha256"].as_str().is_some());

    Ok(())
}
