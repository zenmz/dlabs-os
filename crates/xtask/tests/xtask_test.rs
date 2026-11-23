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
