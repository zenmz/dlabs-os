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

fn run_key_issue_stdin(binary: &str, args: &[&str], stdin_data: &str, envs: &[(&str, &str)]) -> std::process::Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut cmd = Command::new(binary);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(stdin_data.as_bytes());
    }
    child.wait_with_output().unwrap()
}

#[test]
fn test_cli_key_issue_command() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let storage_dir = temp.path().join("storage");
    let storage_str = storage_dir.to_str().unwrap();

    // 1. Invalid role fails with English message
    let out_inv = Command::new(binary)
        .args(["key", "issue", "invalid-role", "--storage", storage_str])
        .output()
        .unwrap();
    assert!(!out_inv.status.success());
    let err_inv = String::from_utf8_lossy(&out_inv.stderr);
    assert!(err_inv.contains("Unknown role 'invalid-role'"), "{err_inv}");

    // 2. Unknown argument and invalid --network are rejected (never ignored)
    let out_unk = Command::new(binary)
        .args(["key", "issue", "buyer", "--storage", storage_str, "--bogus"])
        .output()
        .unwrap();
    assert!(!out_unk.status.success());
    assert!(String::from_utf8_lossy(&out_unk.stderr).contains("Unknown argument: '--bogus'"));

    let out_net = Command::new(binary)
        .args(["key", "issue", "buyer", "--storage", storage_str, "--network", "unsupported-net"])
        .output()
        .unwrap();
    assert!(!out_net.status.success());
    assert!(String::from_utf8_lossy(&out_net.stderr).contains("Unsupported network"));

    // 2b. Config error without --storage fails closed instead of falling back to relative ./storage
    let bad_data_dir = temp.path().join("bad_config_dir");
    std::fs::create_dir_all(&bad_data_dir).unwrap();
    std::fs::write(bad_data_dir.join("config.toml"), b"not valid = [ toml").unwrap();
    let out_cfg_err = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer"],
        "correct horse battery staple 123\n",
        &[("DLABS_DATA_DIR", bad_data_dir.to_str().unwrap())],
    );
    assert!(!out_cfg_err.status.success());
    assert!(String::from_utf8_lossy(&out_cfg_err.stderr).contains("Failed to load configuration"));

    // 3. Mismatched repeat passphrase on stdin fails
    let out_mismatch = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str],
        "correct horse battery staple 123\ncorrect horse battery staple 999\n",
        &[],
    );
    assert!(!out_mismatch.status.success());
    assert!(String::from_utf8_lossy(&out_mismatch.stderr).contains("Passphrases do not match"));

    // 4. Weak passphrase fails
    let out_weak = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str],
        "short\nshort\n",
        &[],
    );
    assert!(!out_weak.status.success());
    let err_weak = String::from_utf8_lossy(&out_weak.stderr);
    assert!(err_weak.contains("Passphrase is too weak"), "{err_weak}");

    // 5. Valid key issuance via stdin succeeds cleanly
    let out_ok = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str],
        "correct horse battery staple 123\ncorrect horse battery staple 123\n",
        &[],
    );
    assert!(out_ok.status.success(), "stderr={}", String::from_utf8_lossy(&out_ok.stderr));
    let out_str = String::from_utf8_lossy(&out_ok.stdout);
    assert!(out_str.contains("Key for role \"buyer\" generated."), "{out_str}");
    assert!(out_str.contains("Public key:"));
    let envelope_path = storage_dir.join("licensing/keys/buyer.envelope.json");
    assert!(envelope_path.exists());

    // 6. Duplicate fails without force
    let out_dup = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str],
        "correct horse battery staple 123\n",
        &[],
    );
    assert!(!out_dup.status.success());
    let err_dup = String::from_utf8_lossy(&out_dup.stderr);
    assert!(err_dup.contains("already exists"), "{err_dup}");

    let original_bytes = std::fs::read(&envelope_path).unwrap();

    // 6b. Force with a weak passphrase leaves existing envelope intact
    let out_force_weak = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str, "--force"],
        "short\nshort\n",
        &[],
    );
    assert!(!out_force_weak.status.success());
    assert_eq!(std::fs::read(&envelope_path).unwrap(), original_bytes);

    // Seed failed attempts file to ensure --force resets it when issuing a valid key
    let attempts_path = storage_dir.join("licensing/keys/buyer.attempts.json");
    std::fs::write(&attempts_path, r#"{"count":6,"last_attempt_at":1700000000}"#).unwrap();

    // 7. Duplicate succeeds with force, atomically replacing envelope and resetting attempts
    let out_force = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_str, "--force"],
        "correct horse battery staple 456\ncorrect horse battery staple 456\n",
        &[],
    );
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

#[test]
fn test_cli_update_adopts_workspace_from_plugin_subdir_reports_skips_and_terjadwal_db() {
    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();

    let run_git = |args: &[&str], dir: &std::path::Path| {
        let st = Command::new("git").args(args).current_dir(dir).status().unwrap();
        assert!(st.success(), "git {args:?} failed in {}", dir.display());
    };
    let init_repo = |bare: &std::path::Path, seed: &std::path::Path, clone: &std::path::Path| {
        std::fs::create_dir_all(bare).unwrap();
        run_git(&["init", "--bare", "-b", "main"], bare);
        std::fs::create_dir_all(seed).unwrap();
        run_git(&["init", "-b", "main"], seed);
        run_git(&["config", "user.name", "T"], seed);
        run_git(&["config", "user.email", "t@example.com"], seed);
        std::fs::write(seed.join("README.md"), "init\n").unwrap();
        run_git(&["add", "."], seed);
        run_git(&["commit", "-m", "init"], seed);
        run_git(&["remote", "add", "origin", bare.to_str().unwrap()], seed);
        run_git(&["push", "-u", "origin", "main"], seed);

        run_git(&["clone", bare.to_str().unwrap(), clone.to_str().unwrap()], temp.path());
        run_git(&["config", "user.name", "T"], clone);
        run_git(&["config", "user.email", "t@example.com"], clone);
    };

    let core_dir = temp.path().join("core_ws");
    let core_seed = temp.path().join("core_seed");
    std::fs::create_dir_all(&core_seed).unwrap();
    std::fs::write(core_seed.join(".gitignore"), "/plugins/\n/widgets/\n").unwrap();
    init_repo(&temp.path().join("core.git"), &core_seed, &core_dir);
    let plugin_dir = core_dir.join("plugins/DProject");
    let widget_dir = core_dir.join("widgets/CustomWidget");
    std::fs::create_dir_all(core_dir.join("plugins")).unwrap();
    std::fs::create_dir_all(core_dir.join("widgets")).unwrap();
    init_repo(&temp.path().join("dproject.git"), &temp.path().join("dp_seed"), &plugin_dir);
    init_repo(&temp.path().join("widget.git"), &temp.path().join("w_seed"), &widget_dir);

    // 1. Running from inside plugins/DProject resolves core to core_ws (NOT plugins/DProject) and lists plugin:DProject + widget:CustomWidget.
    let out_sub = Command::new(binary)
        .args(["update", "check", "--no-fetch"])
        .current_dir(&plugin_dir)
        .env_remove("DLABS_WORKSPACE_ROOT")
        .output()
        .unwrap();
    assert!(out_sub.status.success(), "{}", String::from_utf8_lossy(&out_sub.stderr));
    let sub_stdout = String::from_utf8_lossy(&out_sub.stdout);
    assert!(sub_stdout.contains("core: up to date"), "expected core in {sub_stdout}");
    assert!(sub_stdout.contains("plugin:DProject: up to date"), "expected plugin:DProject in {sub_stdout}");
    assert!(sub_stdout.contains("widget:CustomWidget: up to date"), "expected widget:CustomWidget in {sub_stdout}");

    // 2. Skip reasons: push upstream commits to make core & plugin:DProject behind, then check skips.
    let core_seed = temp.path().join("core_seed");
    std::fs::write(core_seed.join("upstream.txt"), "u1\n").unwrap();
    run_git(&["add", "."], &core_seed);
    run_git(&["commit", "-m", "upstream commit"], &core_seed);
    run_git(&["push", "origin", "main"], &core_seed);

    let dp_seed = temp.path().join("dp_seed");
    std::fs::write(dp_seed.join("upstream.txt"), "u2\n").unwrap();
    run_git(&["add", "."], &dp_seed);
    run_git(&["commit", "-m", "upstream dp"], &dp_seed);
    run_git(&["push", "origin", "main"], &dp_seed);

    std::fs::write(plugin_dir.join("dirty.txt"), "wip").unwrap();
    run_git(&["checkout", "--detach"], &widget_dir);
    std::fs::write(core_dir.join("local.txt"), "local").unwrap();
    run_git(&["add", "local.txt"], &core_dir);
    run_git(&["commit", "-m", "unpushed"], &core_dir);

    let out_skips = Command::new(binary)
        .args(["update", "check", "--workspace", core_dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out_skips.status.success());
    let skips_stdout = String::from_utf8_lossy(&out_skips.stdout);
    assert!(skips_stdout.contains("core: skipped — unpushed commits"), "{skips_stdout}");
    assert!(skips_stdout.contains("plugin:DProject: skipped — uncommitted changes"), "{skips_stdout}");
    assert!(skips_stdout.contains("widget:CustomWidget: skipped — HEAD is not on any branch"), "{skips_stdout}");

    // 3. --terjadwal fails closed (exit != 0) when DB is corrupt/missing instead of assuming auto=on.
    let corrupt_data = temp.path().join("corrupt_data");
    std::fs::create_dir_all(&corrupt_data).unwrap();
    std::fs::write(corrupt_data.join("core.sqlite"), b"not a sqlite file").unwrap();
    let out_corrupt = Command::new(binary)
        .args(["update", "apply", "--terjadwal", "--workspace", core_dir.to_str().unwrap()])
        .env("DLABS_DATA_DIR", &corrupt_data)
        .output()
        .unwrap();
    assert!(!out_corrupt.status.success(), "--terjadwal must fail on DB error instead of assuming auto=on");

    // 4. --terjadwal honours updater_auto=false when readable from SQLite.
    let data_dir = temp.path().join("valid_data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let pool = dlabs_db::DbPool::connect(data_dir.join("core.sqlite")).await.unwrap();
        dlabs_db::migrate(&pool).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES (?, ?)")
            .bind("updater_auto")
            .bind(r#"{"auto":false}"#)
            .execute(pool.inner())
            .await
            .unwrap();
    });
    let out_disabled = Command::new(binary)
        .args(["update", "apply", "--terjadwal", "--workspace", core_dir.to_str().unwrap()])
        .env("DLABS_DATA_DIR", &data_dir)
        .output()
        .unwrap();
    assert!(out_disabled.status.success());
    let disabled_stdout = String::from_utf8_lossy(&out_disabled.stdout);
    assert!(disabled_stdout.contains("Automatic updates are disabled; nothing pulled."), "{disabled_stdout}");

    // 5. Scheduled unit core-self-update is discovered by supervisor scan_manifests.
    let workspace_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let discovery = dlabs_core::scan_manifests(workspace_root, &[]);
    let unit = discovery.units.iter().find(|u| u.slug == "core-self-update").expect("core-self-update unit missing");
    assert!(unit.schedule.is_some());
    assert!(unit.program.iter().any(|p| p == "--terjadwal"));
}

#[tokio::test]
async fn test_cli_issued_buyer_key_can_place_dmarket_order() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use dlabs_licensing::canonical::Canonical;
    use dlabs_licensing::capability::Capability;
    use dlabs_licensing::cert::{OperationalSignerCert, RootKey, SignatureEntry, SignerEndpointBinding};
    use dlabs_licensing::domain_separation::{
        NETWORK_ID, OBJECT_PRODUCT_DEFINITION, OBJECT_VENDOR_OFFER, SCHEMA_VERSION, TAG,
    };
    use dlabs_licensing::store::StoredCert;
    use dlabs_licensing::{AuthorityEvent, AuthorityIngestPipeline, IngestOutcome, RootPolicyStore, SignedStruct};
    use dlabs_plugin_host::permissions::PackagePermissions;
    use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager, PluginHostServices};
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use std::sync::Arc;
    use tokio::sync::RwLock;
    use tower::ServiceExt;

    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let temp = tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let storage_dir = root.join("storage");
    let packages_dir = root.join("packages");
    std::fs::create_dir_all(&storage_dir).unwrap();
    std::fs::create_dir_all(packages_dir.join("dmarket")).unwrap();

    // 1. Issue buyer key via CLI binary using stdin (never --passphrase CLI arg).
    let passphrase = "cli-buyer-passphrase-order-test";
    let issued = run_key_issue_stdin(
        binary,
        &["key", "issue", "buyer", "--storage", storage_dir.to_str().unwrap()],
        &format!("{passphrase}\n{passphrase}\n"),
        &[],
    );
    assert!(issued.status.success(), "stderr={}", String::from_utf8_lossy(&issued.stderr));

    // 2. Wire core DB + P2P node + DMarket WASM pointing at that same CLI storage_dir.
    let core_pool = dlabs_db::DbPool::connect(root.join("core.sqlite")).await.unwrap();
    dlabs_db::migrate(&core_pool).await.unwrap();
    dlabs_jobs::init_jobs_table(&core_pool).await.unwrap();

    let p2p_dir = root.join("p2p");
    std::fs::create_dir_all(&p2p_dir).unwrap();
    let p2p_cfg_path = p2p_dir.join("config.json");
    std::fs::write(&p2p_cfg_path, br#"{"relay_mode":"disabled"}"#).unwrap();
    let p2p_cfg = dlabs_p2p::P2pConfig::new("127.0.0.1:0".parse().unwrap(), p2p_dir.join("identity.key"), p2p_cfg_path);
    let p2p = Arc::new(dlabs_p2p::P2pNode::start(p2p_cfg).await.unwrap());
    let seller_endpoint = p2p.endpoint_id().to_string();

    let cfg = Arc::new(dlabs_config::Config::for_data_dir(root.clone()));
    let resolver = Arc::new(RwLock::new(Some(
        dlabs_http::licensing_routes::package_license_resolver(core_pool.clone(), cfg.package_roots()),
    )));
    let services = PluginHostServices {
        base_packages_dir: packages_dir,
        keyvault_storage: Some(storage_dir),
        license_resolver: resolver,
        p2p: Some(p2p.clone()),
        event_bus: Arc::new(dlabs_events::EventBus::new(256)),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        Arc::new(HostEngine::new().unwrap()),
        Arc::new(CompileCache::new(root.join("cache"))),
        Arc::new(services),
    ));

    let manifest: Value = serde_json::from_str(include_str!("../../../plugins/DMarket/manifest.json")).unwrap();
    let perms = PackagePermissions::from_manifest_value(&manifest).unwrap();
    let wasm = include_bytes!("../../../plugins/DMarket/server/backend.wasm");
    manager
        .load_package_with_options("dmarket", "0.1.0", wasm, Some(PackageLimits::default()), Some(perms), None)
        .await
        .unwrap();
    let dm_pool = manager.get_package("dmarket").await.unwrap().db_pool.clone().unwrap();
    for migration in [
        include_str!("../../../plugins/DMarket/server/migrations/0001_baseline.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0002_storefront_meta_assets_payment_channels.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0003_outbound_submissions.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0004_store_profiles_and_trust.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0005_issuance.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0006_telemetry_and_ratings.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0007_license_migrations.sql"),
        include_str!("../../../plugins/DMarket/server/migrations/0008_order_payments.sql"),
    ] {
        sqlx::raw_sql(migration)
            .execute(&dm_pool)
            .await
            .expect("run dmarket migration");
    }

    let state = dlabs_http::router::AppState::new()
        .with_config(cfg)
        .with_plugin_manager(manager)
        .with_db_pool(core_pool.clone())
        .with_p2p_node(p2p);
    let app = dlabs_http::router::create_app(state);

    // 3. Seed signed catalog product + offer through /api/plugins/dmarket/inbound.
    let seed_hex = |n: u32| format!("{n:064x}");
    let pubkey = |n: u32| Canonical::keypair_from_seed(&seed_hex(n)).unwrap().0;
    let roots_keys: Vec<RootKey> = [1u32, 2, 3]
        .iter()
        .map(|n| RootKey { key_id: format!("r{n}"), pubkey: pubkey(*n) })
        .collect();
    let root_sign = |bytes: &[u8]| -> Vec<SignatureEntry> {
        [1u32, 2, 3]
            .iter()
            .map(|n| SignatureEntry { key_id: format!("r{n}"), signature: Canonical::sign(bytes, &seed_hex(*n)).unwrap() })
            .collect()
    };

    let root_store = RootPolicyStore::new(core_pool.inner().clone());
    root_store.save(roots_keys, 2, Some(1), Some(1000), Some(None)).await.unwrap();
    let mut cert = OperationalSignerCert {
        network_id: NETWORK_ID.into(),
        cert_id: "seller-cli-cert".into(),
        holder_pubkey: pubkey(40),
        capabilities: vec![Capability::CatalogPublish.as_str().into()],
        product_scope: vec!["*".into()],
        quota: None,
        not_before: 1000,
        not_after: 9_999_999_999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: SCHEMA_VERSION,
    };
    cert.root_signatures = root_sign(&cert.signing_bytes().unwrap());
    let mut auth_ev = AuthorityEvent {
        network_id: NETWORK_ID.into(),
        event_id: "ae-cli-seller".into(),
        action: "cert-issue".into(),
        authority_id: "root:epoch1".into(),
        authority_pubkey: None,
        authority_sequence: 1,
        prev_authority_hash: None,
        payload: StoredCert::Operational(cert).to_value(),
        root_epoch: 1,
        signature: None,
        root_signatures: Some(vec![]),
        schema_version: SCHEMA_VERSION,
    };
    auth_ev.root_signatures = Some(root_sign(&auth_ev.signing_bytes().unwrap()));
    let ingest_res = AuthorityIngestPipeline::new(core_pool.inner().clone(), root_store)
        .ingest(&auth_ev)
        .await
        .unwrap();
    assert_eq!(ingest_res.outcome, IngestOutcome::Valid);

    let prod_payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "product_id": "dlabsos-core",
        "display_name": "DLabsOS Core",
        "description": "Core",
        "available_kinds": ["lifetime"],
        "allowed_terms_days": null,
        "compatibility": { "min_kernel": "0.0.0", "max_kernel": null },
        "terms_version": "v1",
        "terms_hash": "te".repeat(32),
        "status": "active",
        "catalog_version": 1,
        "published_at": 1000,
        "publisher_cert_id": "seller-cli-cert",
    });
    let mut prod_data = prod_payload.clone();
    prod_data["signature"] = json!(Canonical::sign(&Canonical::signing_bytes(TAG, OBJECT_PRODUCT_DEFINITION, &prod_payload).unwrap(), &seed_hex(40)).unwrap());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/inbound")
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "kind": "product-definition", "data": prod_data }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let mut binding = SignerEndpointBinding {
        network_id: NETWORK_ID.into(),
        binding_id: "b-cli".into(),
        signer_cert_id: "seller-cli-cert".into(),
        signer_pubkey: pubkey(40),
        endpoint_id: seller_endpoint.clone(),
        encryption_pubkey: "ee".repeat(32),
        binding_sequence: 1,
        not_before: 1000,
        not_after: 9_999_999_999,
        signature_by_signer_key: String::new(),
        signature_by_endpoint_key: None,
        schema_version: SCHEMA_VERSION,
    };
    binding.signature_by_signer_key = binding.sign_with(&seed_hex(40)).unwrap();

    let offer_payload = json!({
        "schema_version": SCHEMA_VERSION,
        "network_id": NETWORK_ID,
        "offer_id": "offer-cli-e2e",
        "seller_signer_pubkey": pubkey(40),
        "seller_cert_id": "seller-cli-cert",
        "signer_endpoint_binding_hash": binding.content_hash().unwrap(),
        "seller_endpoint_id": seller_endpoint,
        "seller_encryption_pubkey": binding.encryption_pubkey,
        "product_id": "dlabsos-core",
        "kind": "lifetime",
        "term_days": null,
        "currency": "IDR",
        "amount_minor": 1000,
        "valid_from": 1000,
        "valid_until": 9_999_999_999i64,
        "note": null,
    });
    let mut offer_data = offer_payload.clone();
    offer_data["signature"] = json!(Canonical::sign(&Canonical::signing_bytes(TAG, OBJECT_VENDOR_OFFER, &offer_payload).unwrap(), &seed_hex(40)).unwrap());
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/inbound")
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(json!({
                    "kind": "vendor-offer",
                    "data": offer_data,
                    "signer_endpoint_binding": serde_json::to_value(&binding).unwrap(),
                }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 4. Place order via POST /api/plugins/dmarket/orders unlocking the CLI-issued buyer key.
    let order_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/plugins/dmarket/orders")
                .method("POST")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "offer_id": "offer-cli-e2e", "passphrase": passphrase }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(order_resp.status(), StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&order_resp.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(body["status"], "submitted");
    assert_eq!(body["request_json"]["requested_product_id"], "dlabsos-core");
}

/// `dlabs-server p2p reload` talks to the running server: a machine without one is a skip, a failed reload is an error.
#[test]
fn p2p_reload_skips_without_a_server_and_fails_on_a_broken_reload() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    let binary = env!("CARGO_BIN_EXE_dlabs-server");
    let run = |data_dir: &std::path::Path| {
        Command::new(binary)
            .args(["p2p", "reload"])
            .env("DLABS_DATA_DIR", data_dir)
            .output()
            .unwrap()
    };

    // 1. Nothing is listening on the configured port.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    drop(closed);
    let temp = tempdir().unwrap();
    std::fs::write(temp.path().join("config.toml"), format!("[ports]\ncore = {closed_port}\n")).unwrap();
    let out = run(temp.path());
    assert!(out.status.success(), "no server is not a failure: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("skipped"));

    // 2. A server that answers 500 fails the command.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let busy_port = listener.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 2\r\n\r\n{}");
    });
    let temp = tempdir().unwrap();
    std::fs::write(temp.path().join("config.toml"), format!("[ports]\ncore = {busy_port}\n")).unwrap();
    let out = run(temp.path());
    server.join().unwrap();
    assert!(!out.status.success(), "a failed reload must exit non-zero");
    assert!(String::from_utf8_lossy(&out.stderr).contains("reload failed"));
}
