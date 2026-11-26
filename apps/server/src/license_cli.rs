//! Licensing diagnostics and administration CLI (`dlabs-server license ...`).
//! Behavioral parity with `LicenseRootPolicySeedCommand` and `LicenseGateCheck`.

#![allow(clippy::print_stdout)]

use dlabs_db::{DbPool, migrate};
use dlabs_licensing::{GateReadiness, LicenseService, LicenseStore, RootPolicyConfig, RootPolicyStore};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

pub async fn handle_license_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "gate-check" => handle_gate_check(&args[1..]).await,
        "root-policy:seed" | "seed-root-policy" => handle_seed_root_policy(&args[1..]).await,
        other => {
            eprintln!("Unknown license command: '{other}'");
            eprintln!("Run 'dlabs-server license --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Licensing Administration CLI");
    println!();
    println!("Usage: dlabs-server license <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  gate-check            Check core license gate readiness and trial status");
    println!("  seed-root-policy      Seed genesis RootPolicy (public keys + threshold)");
    println!("  help                  Show this help message");
    println!();
    println!("Options for gate-check:");
    println!("  --simulate            Simulate closed surface behavior");
    println!("  --json                Output results as JSON");
    println!();
    println!("Options for seed-root-policy:");
    println!("  --file <PATH>         Genesis JSON file containing root policy keys");
    println!("  --force               Overwrite existing stored root policy");
    println!("  --dry-run             Validate and report, write nothing");
}

async fn handle_gate_check(args: &[String]) -> ExitCode {
    let as_json = args.iter().any(|arg| arg == "--json");
    let simulate = args.iter().any(|arg| arg == "--simulate");

    let mut config = match dlabs_config::Config::load(None, None) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::FAILURE;
        }
    };
    config.adopt_package_workspace_root();
    let pool = match DbPool::connect(&config.core_db_path()).await {
        Ok(pool) => pool,
        Err(e) => {
            eprintln!("Failed to open core database {}: {e}", config.core_db_path().display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = migrate(&pool).await {
        eprintln!("Failed to migrate core database: {e}");
        return ExitCode::FAILURE;
    }

    let license = LicenseService::new(dlabs_http::licensing_routes::machine_trial_service());
    let roots = dlabs_config::PackageRoots::new(
        &config.workspace_root,
        config.install_root.as_deref().unwrap_or(&config.workspace_root),
    );
    let armed = dlabs_http::licensing_routes::core_gate_enabled();
    let recovery = dlabs_http::licensing_routes::RECOVERY_SURFACES;
    let readiness = GateReadiness::new(
        pool.inner().clone(),
        &license,
        dlabs_http::licensing_routes::installed_surfaces(roots),
        recovery,
        armed,
    );
    let summary = match readiness.summary().await {
        Ok(summary) => summary,
        Err(e) => {
            eprintln!("Failed to read gate readiness: {e}");
            return ExitCode::FAILURE;
        }
    };

    if as_json {
        println!("{}", serde_json::to_string_pretty(&summary).unwrap_or_else(|_| summary.to_string()));
        return ExitCode::SUCCESS;
    }

    println!();
    println!("=== CORE LICENSE GATE READINESS DIAGNOSTICS ===");
    println!();
    let gate = if armed { "ARMED (Fail-Closed)" } else { "DISARMED (Fail-Open / Observing)" };
    println!("{:<28} : {gate}", "Core Gate Status");
    println!("{:<28} : {} days", "Consecutive Healthy Days", summary["healthy_streak_days"].as_i64().unwrap_or(0));
    println!("{:<28} : {} days", "Total Days Observed", summary["observed_days"].as_i64().unwrap_or(0));
    println!("{:<28} : {}", "Core License Status", summary["core_status"].as_str().unwrap_or("unknown"));
    let allowed = if summary["core_allowed"].as_bool().unwrap_or(false) { "Yes" } else { "No" };
    println!("{:<28} : {allowed}", "Core Access Allowed");

    println!();
    println!("=== TRIAL STATUS ===");
    println!("  {:<16} {:<24} {:<16} Clock Integrity", "Product", "Trial Status", "Trial Remaining");
    let store = LicenseStore::new(pool.inner().clone());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    for product in ["dlabsos-core", "dlabsos-dkit"] {
        match license.trial_service().evaluate(&store, product).await {
            Ok(eval) => {
                let remaining = eval.days_left(now).map_or_else(|| "-".to_string(), |d| format!("{d} days"));
                let clock = if eval.clock_suspicious { "SUSPICIOUS (Clock Rolled Back)" } else { "Normal" };
                println!("  {:<16} {:<24} {:<16} {clock}", product, eval.state.as_str(), remaining);
            }
            Err(e) => println!("  {product:<16} error: {e}"),
        }
    }

    let simulation = readiness.simulate();
    let list = |key: &str| -> Vec<String> {
        simulation[key].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    };
    println!();
    println!("=== RESTRICTED SHELL SIMULATION ===");
    println!("Protected Recovery Surfaces (Stay Open): {} surfaces", recovery.len());
    println!(
        "Work Surfaces That Will Close: {} surfaces ({} plugins, {} widgets)",
        simulation["count"].as_i64().unwrap_or(0),
        list("plugins").len(),
        list("widgets").len()
    );
    if simulate {
        println!();
        println!("Recovery Surfaces: {}", recovery.join(", "));
        println!("Closed Surfaces: {}", list("slugs").join(", "));
    }
    println!();

    ExitCode::SUCCESS
}

/// `license:root-policy:seed`: only public keys + threshold; exits 0 when there is nothing to seed (boot-safe).
async fn handle_seed_root_policy(args: &[String]) -> ExitCode {
    let mut file_path: Option<PathBuf> = None;
    let mut force = false;
    let mut dry_run = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => dry_run = true,
            "--force" => force = true,
            "--file" => {
                if i + 1 < args.len() {
                    i += 1;
                    file_path = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--file=") => {
                file_path = Some(PathBuf::from(&arg["--file=".len()..]));
            }
            _ => {}
        }
        i += 1;
    }

    // A present-but-broken genesis is a hard error; only "no genesis" is soft.
    let genesis = match file_path {
        Some(path) => {
            if !path.is_file() {
                eprintln!("Genesis file not found: {}", path.display());
                return ExitCode::FAILURE;
            }
            let raw = fs::read_to_string(&path).ok().and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok());
            let Some(raw) = raw.filter(serde_json::Value::is_object) else {
                eprintln!("Genesis file is not readable JSON: {}", path.display());
                return ExitCode::FAILURE;
            };
            RootPolicyConfig::normalise_genesis(&raw, &path.display().to_string())
        }
        None => {
            let config = RootPolicyConfig::from_env();
            if config.root_keys.is_empty() {
                println!("license:root-policy:seed — no genesis to seed, skipped.");
                return ExitCode::SUCCESS;
            }
            RootPolicyConfig::normalise_genesis(&config.to_value(), "config licensing.root_policy")
        }
    };
    let genesis = match genesis {
        Ok(genesis) => genesis,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    let mut config = match dlabs_config::Config::load(None, None) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::FAILURE;
        }
    };
    config.adopt_package_workspace_root();
    let pool = match DbPool::connect(&config.core_db_path()).await {
        Ok(pool) => pool,
        Err(e) => {
            eprintln!("Failed to open core database {}: {e}", config.core_db_path().display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = migrate(&pool).await {
        eprintln!("Failed to migrate core database: {e}");
        return ExitCode::FAILURE;
    }
    let store = RootPolicyStore::new(pool.inner().clone());

    match store.is_stored().await {
        // Silent overwrite would let a reboot repoint the install to another root.
        Ok(true) if !force => {
            println!("license:root-policy:seed — root policy already stored, skipped (use --force to overwrite).");
            return ExitCode::SUCCESS;
        }
        Ok(_) => {}
        Err(e) => {
            eprintln!("Failed to read the stored root policy: {e}");
            return ExitCode::FAILURE;
        }
    }

    println!(
        "Genesis: epoch {}, threshold {}, {} root keys.",
        genesis.epoch,
        genesis.threshold,
        genesis.root_keys.len()
    );
    for key in &genesis.root_keys {
        println!("  · {} {}", key.key_id, key.pubkey);
    }

    if dry_run {
        println!("--dry-run: nothing written.");
        return ExitCode::SUCCESS;
    }

    let key_count = genesis.root_keys.len();
    match store
        .save(genesis.root_keys, genesis.threshold, Some(genesis.epoch), Some(genesis.valid_from), Some(genesis.valid_until))
        .await
    {
        Ok(policy) => {
            println!(
                "license:root-policy:seed — root policy epoch {} seeded ({}-of-{key_count}).",
                policy.epoch, policy.threshold
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Root policy rejected: {e}");
            ExitCode::FAILURE
        }
    }
}
