//! Supervisor and daemon operational status CLI (`dlabs-server runner ...`), as upstream `RunnerStatusCommand`.

#![allow(clippy::print_stdout)]

use dlabs_core::{DaemonHealthService, RunnerClient};
use serde_json::Value;
use std::process::ExitCode;

pub async fn handle_runner_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "status" => handle_status(&args[1..]).await,
        other => {
            eprintln!("Unknown runner command: '{other}'");
            eprintln!("Run 'dlabs-server runner --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Runner & Daemon Health CLI");
    println!();
    println!("Usage: dlabs-server runner <command> [OPTIONS]");
    println!();
    println!("The daemon supervisor runs inside dlabs-server / the desktop app (disabled by --no-sidecars).");
    println!();
    println!("Commands:");
    println!("  status                Show operational status of all background daemons");
    println!("  help                  Show this help message");
    println!();
    println!("Options for status:");
    println!("  --json                Output results as JSON");
}

/// Health service against the configured node's supervisor (port and token from its data dir).
pub fn configured_health() -> Result<DaemonHealthService, String> {
    let mut config = dlabs_config::Config::load(None, None).map_err(|e| format!("Failed to load configuration: {e}"))?;
    config.adopt_package_workspace_root();
    Ok(DaemonHealthService::new(Some(RunnerClient::from_config(&config)), config.workspace_root.clone()))
}

async fn handle_status(args: &[String]) -> ExitCode {
    let as_json = args.iter().any(|arg| arg == "--json");
    let health = match configured_health() {
        Ok(health) => health,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let status = health.get_daemons_status().await;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&status).unwrap_or_else(|_| status.to_string()));
        return ExitCode::SUCCESS;
    }

    println!("====================================================");
    println!("      DLabsOS Daemon & System Health Status         ");
    println!("====================================================");
    println!("Runner Host  : {}", status["runner_url"].as_str().unwrap_or("-"));
    let online = status["runner_online"].as_bool().unwrap_or(false);
    println!("Runner State : {}", if online { "[ONLINE]" } else { "[OFFLINE]" });
    if let Some(msg) = status["message"].as_str().filter(|m| !m.is_empty()) {
        println!("Note         : {msg}");
    }
    println!();

    match status["daemons"].as_array() {
        Some(list) if !list.is_empty() => {
            println!("{:<16} {:<10} {:<12} {:<8} {:<10} {:<9} {:<10}", "SLUG", "TYPE", "STATUS", "PID", "UPTIME", "RESTARTS", "HEALTH");
            for d in list {
                let pid = d["pid"].as_i64().map_or_else(|| "-".to_string(), |p| p.to_string());
                let health = d["health"].as_str().filter(|h| !h.is_empty()).unwrap_or("ok");
                println!(
                    "{:<16} {:<10} {:<12} {:<8} {:<10} {:<9} {:<10}",
                    d["slug"].as_str().unwrap_or("-"),
                    d["kind"].as_str().unwrap_or("-"),
                    d["status"].as_str().unwrap_or("unknown").to_uppercase(),
                    pid,
                    d["uptime_formatted"].as_str().unwrap_or("-"),
                    d["restart_count"].as_i64().unwrap_or(0),
                    health
                );
            }
        }
        _ => println!("No daemon units reported active."),
    }

    let sys = &status["system"];
    if sys.is_object() {
        let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
        println!();
        println!("Host Resource Summary:");
        println!(
            "  RAM Used     : {} (Peak: {}, Host total: {})",
            text(&sys["memory"]["current_formatted"]),
            sys["memory"]["peak_formatted"].as_str().unwrap_or("-"),
            text(&sys["memory"]["limit"])
        );
        println!(
            "  Disk Capacity: {} used of {} ({}%)",
            text(&sys["disk"]["used_formatted"]),
            text(&sys["disk"]["total_formatted"]),
            sys["disk"]["used_percent"]
        );
        println!("  Platform OS  : {} | DLabsOS {}", text(&sys["os_description"]), text(&sys["app_version"]));
    }
    println!("====================================================");

    ExitCode::SUCCESS
}
