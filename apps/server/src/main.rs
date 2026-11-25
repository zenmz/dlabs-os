//! DLabsOS headless server binary.

#![allow(clippy::print_stdout)]

use dlabs_config::{Config, Profile};
use dlabs_core::LegacyStack;
use dlabs_events::EventBus;
use dlabs_http::{AppState, create_app, run_server};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use tokio::net::TcpListener;

mod daemon_cli;
mod env_cli;
mod license_cli;
mod p2p_cli;
mod package_cli;
mod provision_cli;
mod runner_cli;
mod update_cli;

fn print_top_help() {
    println!("DLabsOS Server Binary & Operator CLI");
    println!();
    println!("Usage: dlabs-server [OPTIONS]");
    println!("       dlabs-server <subcommand> [OPTIONS]");
    println!();
    println!("Operator Subcommands:");
    println!("  package               Manage, install, pack, and inspect packages (.dlpkg)");
    println!("  env                   Environment and credential initialization (env:init)");
    println!("  daemon                Widget daemon artifact build and sync (daemon:sync/build)");
    println!("  runner                Background daemon operational health and installation");
    println!("  license               Core license gate readiness check and root policy seeding");
    println!("  p2p                   P2P daemon listener reload and mailbox compaction");
    println!("  update                Check, apply, and rebuild repository updates");
    println!("  provision             Package prerequisite system provisioning");
    println!();
    println!("Server Options:");
    println!("  --profile <dev|production> Run with specific configuration profile");
    println!("  --config <path>            Explicit path to server configuration TOML");
    println!("  --bind <ip>                Address to bind server listener to (default: 127.0.0.1, or DLABS_HOST)");
    println!("  --no-sidecars              Run standalone without launching legacy sidecars");
    println!("  --print-config             Print resolved server configuration and exit");
    println!("  --help, -h                 Show this help message");
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        match args[1].as_str() {
            "package" => return package_cli::handle_package_command(&args[2..]).await,
            "env" => return env_cli::handle_env_command(&args[2..]).await,
            "daemon" => return daemon_cli::handle_daemon_command(&args[2..]).await,
            "runner" => return runner_cli::handle_runner_command(&args[2..]).await,
            "license" => return license_cli::handle_license_command(&args[2..]).await,
            "p2p" => return p2p_cli::handle_p2p_command(&args[2..]).await,
            "update" => return update_cli::handle_update_command(&args[2..]).await,
            "provision" => return provision_cli::handle_provision_command(&args[2..]).await,
            "--help" | "-h" | "help" => {
                print_top_help();
                return ExitCode::SUCCESS;
            }
            _ => {}
        }
    }
    let mut profile_opt: Option<Profile> = None;
    let mut config_path_opt: Option<PathBuf> = None;
    let mut bind_host_opt: Option<String> = None;
    let mut print_config = false;
    let mut no_sidecars = std::env::var("DLABS_NO_SIDECARS")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--no-sidecars" => {
                no_sidecars = true;
            }
            "--bind" => {
                if i + 1 < args.len() {
                    i += 1;
                    bind_host_opt = Some(args[i].clone());
                } else {
                    eprintln!("Error: --bind requires an IP address or hostname");
                    return ExitCode::from(1);
                }
            }
            arg if arg.starts_with("--bind=") => {
                let val = &arg["--bind=".len()..];
                bind_host_opt = Some(val.to_string());
            }
            "--profile" => {
                if i + 1 < args.len() {
                    i += 1;
                    match Profile::from_str(&args[i]) {
                        Ok(p) => profile_opt = Some(p),
                        Err(e) => {
                            eprintln!("Error parsing --profile: {e}");
                            return ExitCode::from(1);
                        }
                    }
                } else {
                    eprintln!("Error: --profile requires a value (dev or production)");
                    return ExitCode::from(1);
                }
            }
            arg if arg.starts_with("--profile=") => {
                let val = &arg["--profile=".len()..];
                match Profile::from_str(val) {
                    Ok(p) => profile_opt = Some(p),
                    Err(e) => {
                        eprintln!("Error parsing --profile: {e}");
                        return ExitCode::from(1);
                    }
                }
            }
            "--config" => {
                if i + 1 < args.len() {
                    i += 1;
                    config_path_opt = Some(PathBuf::from(&args[i]));
                } else {
                    eprintln!("Error: --config requires a file path");
                    return ExitCode::from(1);
                }
            }
            arg if arg.starts_with("--config=") => {
                let val = &arg["--config=".len()..];
                config_path_opt = Some(PathBuf::from(val));
            }
            "--print-config" => {
                print_config = true;
            }
            "--help" | "-h" => {
                println!("DLabsOS Server Binary");
                println!();
                println!("Usage: dlabs-server [OPTIONS]");
                println!("       dlabs-server package <SUBCOMMAND> [OPTIONS]");
                println!();
                println!("Commands:");
                println!(
                    "  package                      Package manager (install, uninstall, pack, inspect)"
                );
                println!();
                println!("Options:");
                println!("  --profile <dev|production>   Set runtime profile");
                println!("  --config <path>              Path to custom config.toml");
                println!("  --bind <ip>                  Address to bind server listener to (default: 127.0.0.1)");
                println!("  --print-config               Print resolved configuration and exit");
                println!(
                    "  --no-sidecars                Run server without starting supervised sidecars"
                );
                println!("  --help, -h                   Show this help message");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                eprintln!("Use --help for usage information.");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let config_path = config_path_opt.as_deref();
    let config = match Config::load(profile_opt, config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::from(1);
        }
    };

    if print_config {
        print_resolved_config(&config);
        return ExitCode::SUCCESS;
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(&config.log_level)
        .try_init();

    // 1. Optionally supervise legacy sidecar stack in sequence
    let mut legacy_stack: Option<LegacyStack> = None;
    if !no_sidecars {
        let legacy_path = config.resolve_legacy_path();
        let sidecar_logs = config.data_dir.join("logs").join("sidecars");
        let mut stack = LegacyStack::new(legacy_path, config.ports, sidecar_logs);
        println!("Starting supervised legacy sidecar stack...");
        if let Err(e) = stack.start().await {
            eprintln!("Failed to start legacy sidecars: {e}");
            return ExitCode::from(1);
        }
        legacy_stack = Some(stack);
    }

    // 2. Bind core gateway listener
    let bind_host = bind_host_opt
        .or_else(|| std::env::var("DLABS_HOST").ok())
        .or_else(|| std::env::var("DLABS_BIND").ok())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let bind_addr = format!("{}:{}", bind_host, config.ports.core);
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind to {bind_addr}: {e}");
            if let Some(mut stack) = legacy_stack {
                let _ = stack.stop().await;
            }
            return ExitCode::from(1);
        }
    };

    println!(
        "DLabsOS core server running on http://{} (profile: {})",
        bind_addr, config.profile
    );
    println!(
        "Strangler proxy forwarding unported routes to legacy backend at 127.0.0.1:{}",
        config.ports.legacy
    );

    let forwarder = Arc::new(LegacyForwarder::new(config.ports.legacy));
    let ownership = Arc::new(OwnershipMap::default_embedded());

    let event_bus = Arc::new(EventBus::new(100));
    let state = AppState::new(
        forwarder,
        ownership,
        config.ports.legacy,
        config.legacy.force_legacy.clone(),
    )
    .with_event_bus(event_bus);

    let app = create_app(state);

    // 3. Graceful shutdown handler
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            let mut sigterm = signal(SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = async {
                    if let Some(sig) = sigterm.as_mut() {
                        sig.recv().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {},
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        println!("\nShutdown signal received, shutting down gracefully...");
        let _ = shutdown_tx.send(());
    });

    let server_task = tokio::spawn(async move { run_server(listener, app).await });

    tokio::select! {
        res = server_task => {
            if let Ok(Err(e)) = res {
                eprintln!("Server error: {e}");
            }
        }
        _ = shutdown_rx => {}
    }

    // 4. Gracefully terminate supervised sidecars in reverse order
    if let Some(mut stack) = legacy_stack {
        println!("Stopping supervised legacy sidecars...");
        if let Err(e) = stack.stop().await {
            eprintln!("Error stopping sidecars: {e}");
        }
    }

    println!("DLabsOS core server shut down cleanly.");
    ExitCode::SUCCESS
}

fn print_resolved_config(config: &Config) {
    println!("DLabsOS Configuration:");
    println!("  Profile:       {}", config.profile);
    println!("  Data Dir:      {}", config.data_dir.display());
    println!(
        "  Legacy Path:   {}",
        config
            .legacy_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "-".to_string())
    );
    println!("  Log Level:     {}", config.log_level);
    println!();
    println!("Ports:");
    println!("  Core:          {}", config.ports.core);
    println!("  Legacy:        {}", config.ports.legacy);
    println!("  Realtime:      {}", config.ports.realtime);
    println!("  P2P:           {}", config.ports.p2p);
    println!("  Metrics:       {}", config.ports.metrics);
    println!("  PTY:           {}", config.ports.pty);
    println!("  Runner:        {}", config.ports.runner);
    println!("  AI Chat:       {}", config.ports.ai_chat);
    println!("  Code Server:   {}", config.ports.code_server);
    if !config.legacy.force_legacy.is_empty() {
        println!("  Force Legacy:  {}", config.legacy.force_legacy.join(", "));
    }
}
