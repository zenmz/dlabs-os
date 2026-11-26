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
    assert!(stdout.contains("key"));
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
    let data = tempdir().unwrap();

    // Text status
    let output = Command::new(binary)
        .args(["runner", "status"])
        .env("DLABS_DATA_DIR", data.path())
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
    assert!(stdout.contains("Host Resource Summary"));

    // JSON status: a fresh node has no supervisor token, so nothing is installed or online.
    let output_json = Command::new(binary)
        .args(["runner", "status", "--json"])
        .env("DLABS_DATA_DIR", data.path())
        .output()
        .unwrap();
    assert!(output_json.status.success());
    let json_val: serde_json::Value = serde_json::from_slice(&output_json.stdout).unwrap();
    assert!(json_val["runner_url"].is_string());
    assert_eq!(json_val["runner_installed"], false);
    assert!(json_val["daemons"].is_array());
    assert!(json_val["system"]["disk"]["total_bytes"].as_u64().unwrap() > 0);
}

#[test]
fn test_cli_daemon_sync_and_build() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let data = tempdir().unwrap();

    // Daemon sync dry run lists declared units without touching the supervisor
    let output = Command::new(binary)
        .args(["daemon", "sync", "--dry-run"])
        .env("DLABS_DATA_DIR", data.path())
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

    // A real sync needs a supervisor; a fresh node has none
    let output_sync = Command::new(binary)
        .args(["daemon", "sync"])
        .env("DLABS_DATA_DIR", data.path())
        .output()
        .unwrap();
    assert!(!output_sync.status.success());

    // Building a slug no manifest declares fails
    let output_build = Command::new(binary)
        .args(["daemon", "build", "--slug", "no-such-daemon"])
        .env("DLABS_DATA_DIR", data.path())
        .output()
        .unwrap();
    assert!(!output_build.status.success());
    let stderr_build = String::from_utf8_lossy(&output_build.stderr);
    assert!(stderr_build.contains("Slug not declared by any manifest: no-such-daemon"));
}

#[test]
fn test_cli_license_gate_check_and_seed() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let data = tempdir().unwrap();

    // Gate check JSON records today's observation on a fresh node
    let output = Command::new(binary)
        .args(["license", "gate-check", "--json"])
        .env("DLABS_DATA_DIR", data.path())
        .env_remove("LICENSING_CORE_GATE")
        .output()
        .unwrap();
    if !output.status.success() {
        eprintln!("STDOUT: {}", String::from_utf8_lossy(&output.stdout));
        eprintln!("STDERR: {}", String::from_utf8_lossy(&output.stderr));
    }
    assert!(output.status.success());
    let val: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(val["armed"], false);
    assert_eq!(val["core_status"], "absent");
    assert_eq!(val["core_allowed"], false);
    assert_eq!(val["observed_days"], 1);
    assert!(val["would_block"]["slugs"].is_array());

    // Text report, with the simulated closed surfaces
    let output_text = Command::new(binary)
        .args(["license", "gate-check", "--simulate"])
        .env("DLABS_DATA_DIR", data.path())
        .output()
        .unwrap();
    assert!(output_text.status.success());
    let text = String::from_utf8_lossy(&output_text.stdout);
    for needle in ["CORE LICENSE GATE READINESS DIAGNOSTICS", "Core Gate Status", "TRIAL STATUS", "RESTRICTED SHELL SIMULATION", "Recovery Surfaces:", "Closed Surfaces:"] {
        assert!(text.contains(needle), "missing {needle}: {text}");
    }

    // Without a genesis the seed is a boot-safe no-op.
    let output_seed = Command::new(binary)
        .args(["license", "seed-root-policy", "--dry-run"])
        .env_remove("LICENSING_ROOT_KEYS")
        .output()
        .unwrap();
    assert!(output_seed.status.success());
    let stdout = String::from_utf8_lossy(&output_seed.stdout);
    assert!(stdout.contains("no genesis to seed, skipped"), "{stdout}");

    // A present-but-broken genesis is a hard error, rejected before any write.
    let genesis = std::env::temp_dir().join(format!("dlabs-genesis-{}.json", std::process::id()));
    std::fs::write(&genesis, r#"{"threshold": 1, "root_keys": [{"key_id": "a", "pubkey": "not-hex"}]}"#).unwrap();
    let output_bad = Command::new(binary)
        .args(["license", "seed-root-policy", "--dry-run", "--file"])
        .arg(&genesis)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&genesis);
    assert!(!output_bad.status.success());
    assert!(String::from_utf8_lossy(&output_bad.stderr).contains("64 hex characters"));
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
    assert!(stdout_upd.contains("core:") || stdout_upd.contains("No git clones in this installation"));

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

#[test]
fn test_cli_key_issue_command() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let storage_dir = temp.path().join("storage");

    // 1. Invalid role fails
    let out_inv = Command::new(binary)
        .args(["key", "issue", "invalid-role", "--storage", storage_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!out_inv.status.success());
    let err_inv = String::from_utf8_lossy(&out_inv.stderr);
    assert!(err_inv.contains("Role tidak dikenal"));

    // 2. Weak passphrase fails
    let out_weak = Command::new(binary)
        .args([
            "key",
            "issue",
            "buyer",
            "--storage",
            storage_dir.to_str().unwrap(),
            "--passphrase",
            "short",
        ])
        .output()
        .unwrap();
    assert!(!out_weak.status.success());
    let err_weak = String::from_utf8_lossy(&out_weak.stderr);
    assert!(err_weak.contains("Passphrase terlalu lemah"));

    // 3. Valid key issuance succeeds
    let out_ok = Command::new(binary)
        .args([
            "key",
            "issue",
            "buyer",
            "--storage",
            storage_dir.to_str().unwrap(),
            "--passphrase",
            "correct horse battery staple 123",
        ])
        .output()
        .unwrap();
    assert!(out_ok.status.success());
    let out_str = String::from_utf8_lossy(&out_ok.stdout);
    assert!(out_str.contains("Key role \"buyer\" berhasil digenerate."));
    let envelope_path = storage_dir.join("licensing/keys/buyer.envelope.json");
    assert!(envelope_path.exists());

    // 4. Duplicate fails without force
    let out_dup = Command::new(binary)
        .args([
            "key",
            "issue",
            "buyer",
            "--storage",
            storage_dir.to_str().unwrap(),
            "--passphrase",
            "correct horse battery staple 123",
        ])
        .output()
        .unwrap();
    assert!(!out_dup.status.success());
    let err_dup = String::from_utf8_lossy(&out_dup.stderr);
    assert!(err_dup.contains("sudah ada"));

    let original_bytes = std::fs::read(&envelope_path).unwrap();

    // 4b. Force with a weak passphrase leaves existing envelope intact
    let out_force_weak = Command::new(binary)
        .args([
            "key",
            "issue",
            "buyer",
            "--storage",
            storage_dir.to_str().unwrap(),
            "--passphrase",
            "short",
            "--force",
        ])
        .output()
        .unwrap();
    assert!(!out_force_weak.status.success());
    assert_eq!(std::fs::read(&envelope_path).unwrap(), original_bytes);

    // Seed failed attempts file to ensure --force resets it when issuing a valid key
    let attempts_path = storage_dir.join("licensing/keys/buyer.attempts.json");
    std::fs::write(&attempts_path, r#"{"count":6,"last_attempt_at":1700000000}"#).unwrap();

    // 5. Duplicate succeeds with force, atomically replacing envelope and resetting attempts
    let out_force = Command::new(binary)
        .args([
            "key",
            "issue",
            "buyer",
            "--storage",
            storage_dir.to_str().unwrap(),
            "--passphrase",
            "correct horse battery staple 456",
            "--force",
        ])
        .output()
        .unwrap();
    assert!(out_force.status.success());
    assert_ne!(std::fs::read(&envelope_path).unwrap(), original_bytes);
    let attempts_raw = std::fs::read_to_string(&attempts_path).unwrap();
    let attempts_json: serde_json::Value = serde_json::from_str(&attempts_raw).unwrap();
    assert_eq!(attempts_json["count"], 0);
    assert!(attempts_json["last_attempt_at"].is_null());
}

#[test]
fn test_cli_update_help() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let output = Command::new(binary)
        .args(["update", "--help"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Installation Update CLI"));
    assert!(stdout.contains("check"));
    assert!(stdout.contains("apply"));
    assert!(stdout.contains("rebuild"));
}

#[test]
fn test_cli_update_no_git_clones() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();

    let output = Command::new(binary)
        .args([
            "update",
            "check",
            "--workspace",
            temp.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No git clones in this installation"));
}

#[test]
fn test_cli_update_check_and_apply_git_repo() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let remote_dir = temp.path().join("remote.git");
    let local_dir = temp.path().join("local");
    let work_dir = temp.path().join("work");

    let run_cmd = |args: &[&str], cwd: &std::path::Path| {
        let out = Command::new("git")
            .args(args)
            .current_dir(cwd)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} in {:?} failed: {}",
            args,
            cwd,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    // 1. Create bare repo and initial commit
    std::fs::create_dir_all(&remote_dir).unwrap();
    run_cmd(&["init", "--bare", "-b", "main"], &remote_dir);

    run_cmd(&["clone", remote_dir.to_str().unwrap(), work_dir.to_str().unwrap()], temp.path());
    run_cmd(&["config", "user.name", "Test"], &work_dir);
    run_cmd(&["config", "user.email", "test@example.com"], &work_dir);
    std::fs::write(work_dir.join("README.md"), "init").unwrap();
    run_cmd(&["add", "README.md"], &work_dir);
    run_cmd(&["commit", "-m", "initial commit"], &work_dir);
    run_cmd(&["push", "origin", "main"], &work_dir);

    // 2. Clone to local (our test workspace)
    run_cmd(&["clone", remote_dir.to_str().unwrap(), local_dir.to_str().unwrap()], temp.path());
    run_cmd(&["config", "user.name", "Test"], &local_dir);
    run_cmd(&["config", "user.email", "test@example.com"], &local_dir);

    // Initial check: up to date
    let out_init = Command::new(binary)
        .args([
            "update",
            "check",
            "--workspace",
            local_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_init.status.success());
    let stdout_init = String::from_utf8_lossy(&out_init.stdout);
    assert!(stdout_init.contains("core: up to date"));

    // 3. Push a new commit from work_dir to remote
    std::fs::write(work_dir.join("feature.txt"), "new feature").unwrap();
    run_cmd(&["add", "feature.txt"], &work_dir);
    run_cmd(&["commit", "-m", "add feature"], &work_dir);
    run_cmd(&["push", "origin", "main"], &work_dir);

    // 4. Check on local: should be 1 commit behind
    let out_check = Command::new(binary)
        .args([
            "update",
            "check",
            "--workspace",
            local_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_check.status.success());
    let stdout_check = String::from_utf8_lossy(&out_check.stdout);
    assert!(stdout_check.contains("core: 1 commits behind"));
    assert!(stdout_check.contains("add feature"));

    // 5. Dry-run apply: should report behind (dry-run) and not pull
    let out_dry = Command::new(binary)
        .args([
            "update",
            "apply",
            "--dry-run",
            "--workspace",
            local_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_dry.status.success());
    let stdout_dry = String::from_utf8_lossy(&out_dry.stdout);
    assert!(stdout_dry.contains("core: 1 commits behind (dry-run)"));
    assert!(!local_dir.join("feature.txt").exists());

    // 6. Real apply with --no-rebuild: should fast-forward and pull
    let out_apply = Command::new(binary)
        .args([
            "update",
            "apply",
            "--no-rebuild",
            "--workspace",
            local_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_apply.status.success());
    let stdout_apply = String::from_utf8_lossy(&out_apply.stdout);
    assert!(stdout_apply.contains("core: pulled 1 commits"));
    assert!(local_dir.join("feature.txt").exists());

    // 7. Check again: up to date
    let out_final = Command::new(binary)
        .args([
            "update:check",
            "--workspace",
            local_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out_final.status.success());
    let stdout_final = String::from_utf8_lossy(&out_final.stdout);
    assert!(stdout_final.contains("core: up to date"));
}
