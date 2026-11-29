//! Installation update CLI (`dlabs-server update ...`).
//! Behavioral parity with `UpdateCheckCommand`, `UpdateApplyCommand`, and `UpdateRebuildCommand`.

#![allow(clippy::print_stdout)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use dlabs_core::support::updater::{
    STATE_BEHIND, STATE_SKIPPED, STATE_UPDATED, Updater, build_frontend, repo_inventory,
};

pub async fn handle_update_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "check" => handle_check(&args[1..]).await,
        "apply" => handle_apply(&args[1..]).await,
        "rebuild" => handle_rebuild_cmd(&args[1..]).await,
        other => {
            eprintln!("Unknown update command: '{other}'");
            eprintln!("Run 'dlabs-server update --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Installation Update CLI");
    println!();
    println!("Usage: dlabs-server update <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  check                 Check for new commits in core and package repositories");
    println!("  apply                 Apply git updates to core and packages and rebuild");
    println!("  rebuild               Rebuild installation assets, migrations, and reload");
    println!("  help                  Show this help message");
    println!();
    println!("Options for check/apply:");
    println!("  --only <REPO>         Limit update operation to specific repository");
    println!("  --workspace <PATH>    Override workspace root path");
    println!("  --dry-run             Report what WOULD be pulled, do not pull (apply only)");
    println!("  --no-rebuild          Pull only; skip the rebuild step (apply only)");
    println!("  --no-fetch            Inspect local state without fetching from remote (check only)");
    println!("  --terjadwal           Called by scheduled unit — honors auto-update switch (apply only)");
}

fn resolve_context(args: &[String]) -> (Option<String>, dlabs_config::Config, PathBuf) {
    let mut only_repo: Option<String> = None;
    let mut custom_workspace: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--only" && i + 1 < args.len() {
            i += 1;
            only_repo = Some(args[i].clone());
        } else if let Some(stripped) = args[i].strip_prefix("--only=") {
            only_repo = Some(stripped.to_string());
        } else if args[i] == "--workspace" && i + 1 < args.len() {
            i += 1;
            custom_workspace = Some(PathBuf::from(&args[i]));
        } else if let Some(stripped) = args[i].strip_prefix("--workspace=") {
            custom_workspace = Some(PathBuf::from(stripped));
        }
        i += 1;
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut config = dlabs_config::Config::load(None, None)
        .unwrap_or_else(|_| dlabs_config::Config::for_data_dir(cwd.clone()));

    if let Some(ws) = custom_workspace {
        config.workspace_root = ws;
    } else {
        config.adopt_package_workspace_root();
    }
    let workspace_root = config.workspace_root.clone();

    (only_repo, config, workspace_root)
}

fn get_updater(workspace_root: &Path, config: &dlabs_config::Config) -> Updater {
    let mut roots: Vec<PathBuf> = config.package_roots().roots().map(Path::to_path_buf).collect();
    let ws = workspace_root.to_path_buf();
    if !roots.contains(&ws) {
        roots.insert(0, ws);
    }
    let repos = repo_inventory(workspace_root, &roots);
    Updater::new(repos)
}

pub async fn handle_check(args: &[String]) -> ExitCode {
    let (only_repo, config, workspace_root) = resolve_context(args);
    let no_fetch = args.iter().any(|a| a == "--no-fetch");

    let updater = get_updater(&workspace_root, &config);
    let report = updater.check(only_repo.as_deref(), !no_fetch).await;

    if report.is_empty() {
        println!("No git clones in this installation — git-based updates have nothing to work with here.");
        return ExitCode::SUCCESS;
    }

    for repo in &report {
        match repo.state.as_str() {
            STATE_BEHIND => println!("  {}: {} commits behind", repo.name, repo.behind),
            STATE_SKIPPED => println!("  {}: skipped — {}", repo.name, repo.reason.as_deref().unwrap_or("unknown reason")),
            _ => println!("  {}: up to date", repo.name),
        }

        for commit in &repo.incoming {
            println!("      {commit}");
        }
    }

    ExitCode::SUCCESS
}

pub async fn handle_apply(args: &[String]) -> ExitCode {
    let (only_repo, config, workspace_root) = resolve_context(args);
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let no_rebuild = args.iter().any(|a| a == "--no-rebuild");
    let terjadwal = args.iter().any(|a| a == "--terjadwal");

    if terjadwal {
        let db_path = config.core_db_path();
        if !db_path.exists() {
            eprintln!("Automatic update check failed: database not found at {}", db_path.display());
            return ExitCode::from(1);
        }
        let opts = dlabs_db::DbPoolOptions {
            create_if_missing: false,
            ..Default::default()
        };
        let pool = match dlabs_db::DbPool::connect_with_options(&db_path, &opts).await {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Automatic update check failed: could not connect to database: {e}");
                return ExitCode::from(1);
            }
        };
        use dlabs_core::support::updater::AUTO_KEY;
        let val: Option<String> = match sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(AUTO_KEY)
            .fetch_optional(pool.inner())
            .await
        {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Automatic update check failed: could not read {AUTO_KEY}: {e}");
                return ExitCode::from(1);
            }
        };
        let auto_enabled = val
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.get("auto").and_then(serde_json::Value::as_bool))
            .unwrap_or(true);

        if !auto_enabled {
            println!("Automatic updates are disabled; nothing pulled.");
            return ExitCode::SUCCESS;
        }
    }

    let updater = get_updater(&workspace_root, &config);
    let result = updater.apply(only_repo.as_deref(), dry_run).await;

    for repo in &result.repos {
        match repo.state.as_str() {
            STATE_UPDATED => println!("  {}: pulled {} commits", repo.name, repo.behind),
            STATE_BEHIND => println!("  {}: {} commits behind (dry-run)", repo.name, repo.behind),
            STATE_SKIPPED => println!("  {}: skipped — {}", repo.name, repo.reason.as_deref().unwrap_or("unknown reason")),
            _ => println!("  {}: up to date", repo.name),
        }
    }

    if result.changed.is_empty() {
        println!("Nothing pulled.");
        return ExitCode::SUCCESS;
    }

    if no_rebuild {
        println!("Code changed but not rebuilt — run 'dlabs-server update rebuild'.");
        return ExitCode::SUCCESS;
    }

    match run_rebuild(&workspace_root, &config).await {
        Ok(()) => {
            println!("Pulled and rebuilt.");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Rebuild failed:\n{err}");
            ExitCode::from(1)
        }
    }
}

pub async fn handle_rebuild_cmd(args: &[String]) -> ExitCode {
    let (_, config, workspace_root) = resolve_context(args);
    match run_rebuild(&workspace_root, &config).await {
        Ok(()) => {
            println!("Installation rebuilt.");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Rebuild failed:\n{err}");
            ExitCode::from(1)
        }
    }
}

async fn run_rebuild(workspace_root: &Path, config: &dlabs_config::Config) -> Result<(), String> {
    if let Err(e) = build_frontend(workspace_root).await {
        return Err(format!("frontend build: {e}"));
    }

    let db_path = config.core_db_path();
    if db_path.exists() {
        let opts = dlabs_db::DbPoolOptions {
            create_if_missing: false,
            ..Default::default()
        };
        let pool = dlabs_db::DbPool::connect_with_options(&db_path, &opts)
            .await
            .map_err(|e| format!("database connect: {e}"))?;
        dlabs_db::migrate(&pool)
            .await
            .map_err(|e| format!("database migrate: {e}"))?;
    }

    let runner = dlabs_core::RunnerClient::from_config(config);
    if runner.installed() {
        runner
            .reload()
            .await
            .map_err(|e| format!("daemon sync: {e}"))?;
    }

    crate::p2p_cli::reload_listener().await?;

    Ok(())
}
