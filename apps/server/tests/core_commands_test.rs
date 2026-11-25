#![allow(clippy::unwrap_used)]

use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_top_level_help_and_subcommands_list() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let output = Command::new(binary)
        .arg("--help")
        .output()
        .unwrap();

    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Server Binary & Operator CLI"));
    assert!(stdout.contains("package"));
    assert!(stdout.contains("env"));
    assert!(stdout.contains("daemon"));
    assert!(stdout.contains("runner"));
    assert!(stdout.contains("license"));
    assert!(stdout.contains("p2p"));
    assert!(stdout.contains("update"));
    assert!(stdout.contains("provision"));
    assert!(stdout.contains("import"));
}

#[test]
fn test_cli_env_init_idempotent_and_dry_run() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let env_file = temp.path().join(".env");
    let example_file = temp.path().join(".env.example");

    std::fs::write(&example_file, "APP_URL=http://localhost\nREVERB_APP_ID=\n").unwrap();

    // 1. Dry run
    let output = Command::new(binary)
        .args([
            "env",
            "init",
            "--path",
            env_file.to_str().unwrap(),
            "--port",
            "8080",
            "--dry-run",
        ])
        .output()
        .unwrap();

    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("(dry-run — .env untouched)"));
    assert!(!env_file.exists());

    // 2. Real run
    let output2 = Command::new(binary)
        .args([
            "env",
            "init",
            "--path",
            env_file.to_str().unwrap(),
            "--port",
            "8080",
        ])
        .output()
        .unwrap();

    assert!(output2.status.success());
    assert!(env_file.exists());
    let content = std::fs::read_to_string(&env_file).unwrap();
    assert!(content.contains("APP_URL=http://127.0.0.1:8080"));
    assert!(content.contains("REVERB_APP_ID="));
    assert!(content.contains("AICHAT_MCP_TOKEN="));

    // 3. Second run should be idempotent
    let output3 = Command::new(binary)
        .args([
            "env",
            "init",
            "--path",
            env_file.to_str().unwrap(),
            "--port",
            "8080",
        ])
        .output()
        .unwrap();

    assert!(output3.status.success());
    let stdout3 = String::from_utf8_lossy(&output3.stdout);
    assert!(stdout3.contains("All required keys are already set — nothing changed."));
}

#[test]
fn test_cli_runner_status_and_json() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // Text status
    let output = Command::new(binary)
        .args(["runner", "status"])
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Daemon & System Health Status"));
    assert!(stdout.contains("Runner Host"));

    // JSON status
    let output_json = Command::new(binary)
        .args(["runner", "status", "--json"])
        .output()
        .unwrap();
    assert!(output_json.status.success());
    let json_val: serde_json::Value = serde_json::from_slice(&output_json.stdout).unwrap();
    assert!(json_val["runner_url"].is_string());
    assert!(json_val["daemons"].is_array());
}

#[test]
fn test_cli_daemon_sync_and_build() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // Daemon sync dry run
    let output = Command::new(binary)
        .args(["daemon", "sync", "--dry-run"])
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Synchronizing daemon units..."));
    assert!(stdout.contains("dry-run"));

    // Daemon build
    let output_build = Command::new(binary)
        .args(["daemon", "build", "--slug", "metricsd"])
        .output()
        .unwrap();
    assert!(output_build.status.success());
    let stdout_build = String::from_utf8_lossy(&output_build.stdout);
    assert!(stdout_build.contains("Building daemon artifact for: metricsd"));
}

#[test]
fn test_cli_license_gate_check_and_seed() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // Gate check JSON
    let output = Command::new(binary)
        .args(["license", "gate-check", "--json"])
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let val: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(val["core_allowed"], true);

    // Seed root policy dry run
    let output_seed = Command::new(binary)
        .args(["license", "seed-root-policy", "--dry-run"])
        .output()
        .unwrap();
    assert!(output_seed.status.success());
    let stdout = String::from_utf8_lossy(&output_seed.stdout);
    assert!(stdout.contains("Seeding genesis RootPolicy..."));
    assert!(stdout.contains("dry-run"));
}

#[test]
fn test_cli_p2p_commands() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // P2P status
    let output_status = Command::new(binary)
        .args(["p2p", "status"])
        .output()
        .unwrap();
    assert!(output_status.status.success());
    let stdout_status = String::from_utf8_lossy(&output_status.stdout);
    assert!(stdout_status.contains("P2P Node Endpoint"));

    // P2P compact
    let output_compact = Command::new(binary)
        .args(["p2p", "compact"])
        .output()
        .unwrap();
    assert!(output_compact.status.success());
    let stdout_compact = String::from_utf8_lossy(&output_compact.stdout);
    assert!(stdout_compact.contains("compacting on-disk store-and-forward mailbox frames"));
}

#[test]
fn test_cli_update_and_provision_commands() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // Update check
    let output_upd = Command::new(binary)
        .args(["update", "check"])
        .output()
        .unwrap();
    assert!(output_upd.status.success());
    let stdout_upd = String::from_utf8_lossy(&output_upd.stdout);
    assert!(stdout_upd.contains("Checking for incoming repository updates..."));

    // Provision sync
    let output_prov = Command::new(binary)
        .args(["provision", "sync", "--slug", "dcontainer"])
        .output()
        .unwrap();
    assert!(output_prov.status.success());
    let stdout_prov = String::from_utf8_lossy(&output_prov.stdout);
    assert!(stdout_prov.contains("Provisioning package-declared system prerequisites..."));
}

#[test]
fn test_cli_import_command_help_and_dry_run() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");

    // Help
    let output_help = Command::new(binary)
        .args(["import", "--help"])
        .output()
        .unwrap();
    assert!(output_help.status.success());
    let stdout_help = String::from_utf8_lossy(&output_help.stdout);
    assert!(stdout_help.contains("DLabsOS Import CLI"));
    assert!(stdout_help.contains("--source"));
    assert!(stdout_help.contains("--target"));
    assert!(stdout_help.contains("--dry-run"));

    // Dry-run on invalid dir fails with validation error
    let temp = tempdir().unwrap();
    let output_dry = Command::new(binary)
        .args(["import", "--source", temp.path().to_str().unwrap(), "--dry-run"])
        .output()
        .unwrap();
    assert!(!output_dry.status.success());
    let stderr_dry = String::from_utf8_lossy(&output_dry.stderr);
    assert!(stderr_dry.contains("validation failed"));
}
