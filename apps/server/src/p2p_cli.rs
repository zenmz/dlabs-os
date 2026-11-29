//! P2P administrative CLI (`dlabs-server p2p ...`).
//! Behavioral parity with `P2pListenReload` and `P2pMailboxCompactCommand`.

#![allow(clippy::print_stdout)]

use dlabs_core::P2pService;
use serde_json::Value;
use std::process::ExitCode;

pub async fn handle_p2p_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "reload" | "listen-reload" => handle_listen_reload().await,
        "compact" | "mailbox-compact" => handle_mailbox_compact(),
        "status" => handle_status(),
        other => {
            eprintln!("Unknown p2p command: '{other}'");
            eprintln!("Run 'dlabs-server p2p --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS P2P Administration CLI");
    println!();
    println!("Usage: dlabs-server p2p <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  reload / listen-reload    Reload the resident p2p:listen process");
    println!("  compact / mailbox-compact Compact and clean expired store-and-forward mailbox frames");
    println!("  status                    Show local P2P node endpoint ID and CA status");
    println!("  help                      Show this help message");
}

async fn handle_listen_reload() -> ExitCode {
    if let Err(e) = reload_listener().await {
        eprintln!("p2p:listen-reload failed: {e}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// Asks the running server to rescan the package roots and reload its runtime; a machine with no server
/// running holds no inbox, so that case is a skip, not a failure.
pub async fn reload_listener() -> Result<(), String> {
    let config = dlabs_config::Config::load(None, None).map_err(|e| e.to_string())?;
    reload_listener_at(config.ports.core).await
}

/// Same reload against an explicit core port, so the CLI test does not need a real install.
pub async fn reload_listener_at(core_port: u16) -> Result<(), String> {
    let url = format!("http://127.0.0.1:{core_port}/api/packages/reload");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let response = match client.post(&url).header("x-dlabsos-request", "true").send().await {
        Ok(response) => response,
        Err(error) if error.is_connect() => {
            println!("p2p:listen-reload — no running DLabsOS server on this machine, skipped.");
            return Ok(());
        }
        Err(error) => return Err(error.to_string()),
    };
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    let failed = body.get("failed").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    if !status.is_success() || !failed.is_empty() {
        return Err(format!("reload failed: {status} {body}"));
    }
    let count = |key: &str| body.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    println!(
        "p2p:listen-reload completed (loaded {}, unloaded {}).",
        count("loaded"),
        count("unloaded")
    );
    Ok(())
}

fn handle_mailbox_compact() -> ExitCode {
    println!("p2p:mailbox-compact — compacting on-disk store-and-forward mailbox frames...");
    let p2p = P2pService::default();
    let res = p2p.mailbox_compact();
    let removed = res.get("removed_count").and_then(Value::as_i64).unwrap_or(0);
    let retained = res.get("retained_count").and_then(Value::as_i64).unwrap_or(0);
    println!("  Removed expired frames : {removed}");
    println!("  Active frames retained : {retained}");
    println!("Mailbox compaction finished.");
    ExitCode::SUCCESS
}

fn handle_status() -> ExitCode {
    let p2p = P2pService::default();
    let ca = p2p.ca_status();
    println!("P2P Node Endpoint : {}", p2p.endpoint_id());
    println!("P2P Daemon Base   : {}", p2p.daemon_base);
    println!("CA Status         : founder={}, valid={}, trusted_cas={}", ca.founder, ca.is_valid, ca.trusted_cas_count);
    ExitCode::SUCCESS
}
