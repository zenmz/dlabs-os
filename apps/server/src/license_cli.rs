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
        "root-keygen" => handle_root_keygen(&args[1..]).await,
        "cert-issue" => handle_cert_issue(&args[1..]).await,
        "cert-revoke" => handle_cert_revoke(&args[1..]).await,
        "certs-export" => handle_certs_export(&args[1..]).await,
        "certs-import" => handle_certs_import(&args[1..]).await,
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
    println!("  root-keygen           Generate this machine's Root shares and a genesis file");
    println!("  cert-issue            Issue a cert signed by the Root threshold");
    println!("  cert-revoke           Revoke a cert signed by the Root threshold");
    println!("  certs-export          Write every accepted authority event as JSON (peer catch-up)");
    println!("  certs-import          Ingest a JSON file from certs-export through the same pipeline");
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

/// `--name value` / `--name=value` pairs; a bare `--flag` becomes `("flag", "true")`.
fn flags(args: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if let Some(rest) = arg.strip_prefix("--") {
            if let Some((name, value)) = rest.split_once('=') {
                out.push((name.to_string(), value.to_string()));
            } else if index + 1 < args.len() && !args[index + 1].starts_with("--") {
                out.push((rest.to_string(), args[index + 1].clone()));
                index += 1;
            } else {
                out.push((rest.to_string(), "true".to_string()));
            }
        }
        index += 1;
    }
    out
}

fn flag<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

fn all<'a>(pairs: &'a [(String, String)], name: &str) -> Vec<String> {
    pairs.iter().filter(|(key, _)| key == name).map(|(_, value)| value.clone()).collect()
}

/// The KeyVault role holding one Root share of this machine.
fn root_role(index: usize) -> String {
    format!("root-{index}")
}

fn root_passphrase(pairs: &[(String, String)]) -> String {
    flag(pairs, "passphrase")
        .map(str::to_string)
        .or_else(|| std::env::var("DLABS_ROOT_PASSPHRASE").ok())
        .unwrap_or_default()
}

fn vault(storage: &std::path::Path, role: &str) -> dlabs_keyvault::HotKeyVault {
    dlabs_keyvault::HotKeyVault::new(
        role,
        dlabs_licensing::domain_separation::NETWORK_ID,
        dlabs_keyvault::KeyVaultPaths::envelope(storage, role),
        std::sync::Arc::from(dlabs_keyvault::MachineIdResolver::detect()),
        dlabs_keyvault::FailedAttemptTracker::new(dlabs_keyvault::KeyVaultPaths::attempts(storage, role)),
    )
}

/// Root shares never leave this process: the genesis file carries public keys only.
async fn handle_root_keygen(args: &[String]) -> ExitCode {
    let pairs = flags(args);
    let shares: usize = flag(&pairs, "shares").and_then(|v| v.parse().ok()).unwrap_or(3);
    let threshold: usize = flag(&pairs, "threshold").and_then(|v| v.parse().ok()).unwrap_or(2);
    let force = pairs.iter().any(|(key, _)| key == "force");
    let out = flag(&pairs, "out").map(std::path::PathBuf::from);
    let passphrase = root_passphrase(&pairs);
    if shares < 2 || threshold < 1 || threshold > shares {
        eprintln!("root-keygen: need at least 2 shares and 1 <= threshold <= shares");
        return ExitCode::FAILURE;
    }
    if !(14..=512).contains(&passphrase.chars().count()) {
        eprintln!("root-keygen: passphrase must be 14..512 characters (--passphrase or DLABS_ROOT_PASSPHRASE)");
        return ExitCode::FAILURE;
    }
    let config = match dlabs_config::Config::load(None, None) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("root-keygen: config: {error}");
            return ExitCode::FAILURE;
        }
    };
    let storage = config.storage_dir();
    let mut keys = Vec::new();
    for index in 1..=shares {
        let role = root_role(index);
        let path = dlabs_keyvault::KeyVaultPaths::envelope(&storage, &role);
        if path.is_file() {
            if !force {
                eprintln!("root-keygen: {role} already exists (use --force to replace it)");
                return ExitCode::FAILURE;
            }
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(dlabs_keyvault::KeyVaultPaths::attempts(&storage, &role));
        }
        match vault(&storage, &role).generate(&passphrase) {
            Ok(envelope) => keys.push((role, envelope.public_key)),
            Err(error) => {
                eprintln!("root-keygen: {role}: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    let genesis = serde_json::json!({
        "epoch": 1,
        "threshold": threshold,
        "root_keys": keys.iter().map(|(key_id, pubkey)| serde_json::json!({ "key_id": key_id, "pubkey": pubkey })).collect::<Vec<_>>(),
    });
    let text = serde_json::to_string_pretty(&genesis).unwrap_or_default();
    match out {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, text.as_bytes()) {
                eprintln!("root-keygen: cannot write {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
            println!("Root shares stored in the KeyVault; genesis written to {}", path.display());
            println!("Next: dlabs-server license seed-root-policy --file {} --force", path.display());
        }
        None => println!("{text}"),
    }
    ExitCode::SUCCESS
}

/// Unlocks `threshold` Root shares and signs `bytes` with them.
fn root_signatures(
    storage: &std::path::Path,
    threshold: usize,
    passphrase: &str,
    bytes: &[u8],
) -> Result<Vec<dlabs_licensing::SignatureEntry>, String> {
    let mut signatures = Vec::new();
    for index in 1..=8 {
        if signatures.len() >= threshold {
            break;
        }
        let role = root_role(index);
        if !dlabs_keyvault::KeyVaultPaths::envelope(storage, &role).is_file() {
            continue;
        }
        let key = vault(storage, &role)
            .unlock(passphrase, chrono::Utc::now().timestamp())
            .map_err(|error| format!("{role}: {error}"))?;
        signatures.push(dlabs_licensing::SignatureEntry {
            key_id: role,
            signature: dlabs_licensing::Canonical::sign(bytes, key.seed_hex()).map_err(|e| e.to_string())?,
        });
    }
    if signatures.len() < threshold {
        return Err(format!("only {} Root share(s) unlocked, threshold is {threshold}", signatures.len()));
    }
    Ok(signatures)
}

/// `(next sequence, prev hash)` the next Root-authored event must continue.
async fn root_chain_head(pool: &DbPool, authority_id: &str) -> Result<(u64, Option<String>), String> {
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT authority_sequence, event_hash FROM license_authority_events WHERE authority_id = ? AND status = 'valid' \
         ORDER BY authority_sequence DESC LIMIT 1",
    )
    .bind(authority_id)
    .fetch_optional(pool.inner())
    .await
    .map_err(|e| e.to_string())?;
    Ok(match row {
        Some((sequence, hash)) => (u64::try_from(sequence).unwrap_or(0) + 1, Some(hash)),
        None => (1, None),
    })
}

async fn open_store() -> Result<(DbPool, dlabs_licensing::RootPolicyStore), String> {
    let config = dlabs_config::Config::load(None, None).map_err(|e| e.to_string())?;
    let pool = DbPool::connect(&config.core_db_path()).await.map_err(|e| e.to_string())?;
    migrate(&pool).await.map_err(|e| e.to_string())?;
    let roots = RootPolicyStore::new(pool.inner().clone());
    Ok((pool, roots))
}

/// Builds a Root-authored event around `payload`, root-signs cert and event, then ingests it.
async fn publish_root_event(pool: &DbPool, roots: &dlabs_licensing::RootPolicyStore, event: &mut dlabs_licensing::AuthorityEvent, storage: &std::path::Path, passphrase: &str) -> ExitCode {
    use dlabs_licensing::SignedStruct;
    let threshold = match roots.current().await {
        Ok(policy) => policy.threshold,
        Err(error) => {
            eprintln!("RootPolicy unreadable: {error}");
            return ExitCode::FAILURE;
        }
    };
    let bytes = match event.signing_bytes() {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("event signing bytes: {error}");
            return ExitCode::FAILURE;
        }
    };
    match root_signatures(storage, threshold, passphrase, &bytes) {
        Ok(signatures) => event.root_signatures = Some(signatures),
        Err(error) => {
            eprintln!("root signatures: {error}");
            return ExitCode::FAILURE;
        }
    }
    let pipeline = dlabs_licensing::AuthorityIngestPipeline::new(pool.inner().clone(), roots.clone());
    match pipeline.ingest(event).await {
        Ok(result) if matches!(result.outcome, dlabs_licensing::IngestOutcome::Valid | dlabs_licensing::IngestOutcome::Duplicate) => {
            println!(
                "{} {} accepted ({:?}, hash {})",
                event.action,
                event.event_id,
                result.outcome,
                result.event_hash.unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Ok(result) => {
            eprintln!("{} rejected: {:?} {}", event.action, result.outcome, result.reason.unwrap_or_default());
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("{} failed: {error}", event.action);
            ExitCode::FAILURE
        }
    }
}


/// Writes the authority events this store accepted so a peer can catch up through `certs-import`.
async fn handle_certs_export(args: &[String]) -> ExitCode {
    let pairs = flags(args);
    let (pool, _roots) = match open_store().await {
        Ok(store) => store,
        Err(error) => {
            eprintln!("certs-export: {error}");
            return ExitCode::FAILURE;
        }
    };
    let events = match dlabs_licensing::export_events(pool.inner()).await {
        Ok(events) => events,
        Err(error) => {
            eprintln!("certs-export: {error}");
            return ExitCode::FAILURE;
        }
    };
    let document = serde_json::json!({
        "network_id": dlabs_licensing::domain_separation::NETWORK_ID,
        "events": events,
    });
    let rendered = serde_json::to_string_pretty(&document).unwrap_or_else(|_| "{}".to_string());
    match flag(&pairs, "out") {
        Some(path) => {
            if let Err(error) = std::fs::write(path, rendered) {
                eprintln!("certs-export: {error}");
                return ExitCode::FAILURE;
            }
            println!("Wrote {} authority events to {path}.", events.len());
        }
        None => println!("{rendered}"),
    }
    ExitCode::SUCCESS
}

/// Imports events from `certs-export`; the local RootPolicy decides every signature and chain link.
async fn handle_certs_import(args: &[String]) -> ExitCode {
    use dlabs_licensing::AuthorityEvent;
    let pairs = flags(args);
    let Some(path) = flag(&pairs, "file") else {
        eprintln!("certs-import: --file <PATH> is required");
        return ExitCode::FAILURE;
    };
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) => {
            eprintln!("certs-import: {error}");
            return ExitCode::FAILURE;
        }
    };
    let document: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("certs-import: {error}");
            return ExitCode::FAILURE;
        }
    };
    let entries = document
        .get("events")
        .and_then(|events| events.as_array())
        .cloned()
        .or_else(|| document.as_array().cloned())
        .unwrap_or_default();
    let mut events = Vec::with_capacity(entries.len());
    for entry in entries {
        match serde_json::from_value::<AuthorityEvent>(entry) {
            Ok(event) => events.push(event),
            Err(error) => {
                eprintln!("certs-import: malformed event: {error}");
                return ExitCode::FAILURE;
            }
        }
    }
    let (pool, roots) = match open_store().await {
        Ok(store) => store,
        Err(error) => {
            eprintln!("certs-import: {error}");
            return ExitCode::FAILURE;
        }
    };
    match dlabs_licensing::import_events(pool.inner(), roots, &events).await {
        Ok(report) => {
            println!(
                "Imported {} events ({} new, {} already known, {} refused).",
                events.len(),
                report.valid,
                report.duplicate,
                report.invalid.len()
            );
            for (event_id, reason) in &report.invalid {
                eprintln!("  refused {event_id}: {reason}");
            }
            if report.invalid.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(error) => {
            eprintln!("certs-import: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn handle_cert_issue(args: &[String]) -> ExitCode {
    use dlabs_licensing::cert::{OperationalSignerCert, ReleaseSignerCert};
    use dlabs_licensing::{AuthorityEvent, SignedStruct};
    let pairs = flags(args);
    let (Some(kind), Some(cert_id), Some(holder)) = (flag(&pairs, "type"), flag(&pairs, "cert-id"), flag(&pairs, "holder")) else {
        eprintln!("cert-issue: --type operational|release-signer, --cert-id and --holder are required");
        return ExitCode::FAILURE;
    };
    let days: i64 = flag(&pairs, "days").and_then(|v| v.parse().ok()).unwrap_or(3650);
    let scope = {
        let scopes = all(&pairs, "scope");
        if scopes.is_empty() { vec!["*".to_string()] } else { scopes }
    };
    let capabilities = all(&pairs, "capability");
    let passphrase = root_passphrase(&pairs);
    let config = match dlabs_config::Config::load(None, None) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("cert-issue: config: {error}");
            return ExitCode::FAILURE;
        }
    };
    let storage = config.storage_dir();
    let (pool, roots) = match open_store().await {
        Ok(store) => store,
        Err(error) => {
            eprintln!("cert-issue: {error}");
            return ExitCode::FAILURE;
        }
    };
    let policy = match roots.current().await {
        Ok(policy) if !policy.root_keys.is_empty() => policy,
        Ok(_) => {
            eprintln!("cert-issue: no RootPolicy yet — run root-keygen then seed-root-policy");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("cert-issue: {error}");
            return ExitCode::FAILURE;
        }
    };
    let now = chrono::Utc::now().timestamp();
    let not_after = now + days * 86400;

    // The certificate carries its own Root signatures; the event carries a signature over itself.
    let cert_value = match kind {
        "operational" => {
            if capabilities.is_empty() {
                eprintln!("cert-issue: an operational cert needs at least one --capability");
                return ExitCode::FAILURE;
            }
            let mut cert = OperationalSignerCert {
                network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
                cert_id: cert_id.to_string(),
                holder_pubkey: holder.to_string(),
                capabilities: capabilities.clone(),
                product_scope: scope.clone(),
                quota: None,
                not_before: now,
                not_after,
                root_epoch: policy.epoch,
                root_signatures: Vec::new(),
                schema_version: dlabs_licensing::domain_separation::SCHEMA_VERSION,
            };
            let bytes = match cert.signing_bytes() {
                Ok(bytes) => bytes,
                Err(error) => {
                    eprintln!("cert-issue: {error}");
                    return ExitCode::FAILURE;
                }
            };
            match root_signatures(&storage, policy.threshold, &passphrase, &bytes) {
                Ok(signatures) => cert.root_signatures = signatures,
                Err(error) => {
                    eprintln!("cert-issue: {error}");
                    return ExitCode::FAILURE;
                }
            }
            serde_json::json!({ "cert_type": "operational-signer", "cert": cert })
        }
        "release-signer" => {
            let mut cert = ReleaseSignerCert {
                network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
                cert_id: cert_id.to_string(),
                holder_pubkey: holder.to_string(),
                product_scope: scope.clone(),
                not_before: now,
                not_after,
                root_epoch: policy.epoch,
                root_signatures: Vec::new(),
                schema_version: dlabs_licensing::domain_separation::SCHEMA_VERSION,
            };
            let bytes = match cert.signing_bytes() {
                Ok(bytes) => bytes,
                Err(error) => {
                    eprintln!("cert-issue: {error}");
                    return ExitCode::FAILURE;
                }
            };
            match root_signatures(&storage, policy.threshold, &passphrase, &bytes) {
                Ok(signatures) => cert.root_signatures = signatures,
                Err(error) => {
                    eprintln!("cert-issue: {error}");
                    return ExitCode::FAILURE;
                }
            }
            serde_json::json!({ "cert_type": "release-signer", "cert": cert })
        }
        other => {
            eprintln!("cert-issue: unknown --type {other} (operational|release-signer)");
            return ExitCode::FAILURE;
        }
    };

    let authority_id = format!("root:epoch{}", policy.epoch);
    let (sequence, prev) = match root_chain_head(&pool, &authority_id).await {
        Ok(head) => head,
        Err(error) => {
            eprintln!("cert-issue: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut event = AuthorityEvent {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        event_id: format!("ae-{cert_id}"),
        action: dlabs_licensing::ACTION_CERT_ISSUE.to_string(),
        authority_id,
        authority_pubkey: None,
        authority_sequence: sequence,
        prev_authority_hash: prev,
        payload: cert_value,
        root_epoch: policy.epoch,
        signature: None,
        root_signatures: None,
        schema_version: dlabs_licensing::domain_separation::SCHEMA_VERSION,
    };
    let code = publish_root_event(&pool, &roots, &mut event, &storage, &passphrase).await;
    if code == ExitCode::SUCCESS {
        println!("Issued {kind} cert {cert_id} for holder {holder} until {not_after} (scope {scope:?}).");
    }
    code
}

async fn handle_cert_revoke(args: &[String]) -> ExitCode {
    use dlabs_licensing::AuthorityEvent;
    let pairs = flags(args);
    let (Some(cert_id), Some(reason)) = (flag(&pairs, "cert-id"), flag(&pairs, "reason")) else {
        eprintln!("cert-revoke: --cert-id and --reason are required");
        return ExitCode::FAILURE;
    };
    let passphrase = root_passphrase(&pairs);
    let config = match dlabs_config::Config::load(None, None) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("cert-revoke: config: {error}");
            return ExitCode::FAILURE;
        }
    };
    let storage = config.storage_dir();
    let (pool, roots) = match open_store().await {
        Ok(store) => store,
        Err(error) => {
            eprintln!("cert-revoke: {error}");
            return ExitCode::FAILURE;
        }
    };
    let policy = match roots.current().await {
        Ok(policy) if !policy.root_keys.is_empty() => policy,
        Ok(_) => {
            eprintln!("cert-revoke: no RootPolicy yet");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("cert-revoke: {error}");
            return ExitCode::FAILURE;
        }
    };
    let now = chrono::Utc::now().timestamp();
    let authority_id = format!("root:epoch{}", policy.epoch);
    let (sequence, prev) = match root_chain_head(&pool, &authority_id).await {
        Ok(head) => head,
        Err(error) => {
            eprintln!("cert-revoke: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut event = AuthorityEvent {
        network_id: dlabs_licensing::domain_separation::NETWORK_ID.to_string(),
        event_id: format!("ae-revoke-{cert_id}-{now}"),
        action: dlabs_licensing::ACTION_CERT_REVOKE.to_string(),
        authority_id,
        authority_pubkey: None,
        authority_sequence: sequence,
        prev_authority_hash: prev,
        payload: serde_json::json!({ "cert_id": cert_id, "reason_code": reason, "revoked_at": now }),
        root_epoch: policy.epoch,
        signature: None,
        root_signatures: None,
        schema_version: dlabs_licensing::domain_separation::SCHEMA_VERSION,
    };
    let code = publish_root_event(&pool, &roots, &mut event, &storage, &passphrase).await;
    if code == ExitCode::SUCCESS {
        println!("Revoked cert {cert_id} ({reason}).");
    }
    code
}
