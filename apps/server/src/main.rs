//! DLabsOS headless server binary.

#![allow(clippy::print_stdout)]

use dlabs_config::{Config, Profile};
use dlabs_events::EventBus;
use dlabs_http::{AppState, create_app, initialize_plugin_host, run_server};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use dlabs_db::{DbPool, migrate};
use std::sync::Arc;
use tokio::net::TcpListener;

mod daemon_cli;
mod env_cli;
mod import_cli;
mod key_cli;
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
    println!("  daemon                Package daemon build and supervisor sync (daemon:sync/build)");
    println!("  runner                Package daemon supervisor and host health status");
    println!("  license               Core license gate readiness check and root policy seeding");
    println!("  key                   KeyVault envelope generation and management (key:issue)");
    println!("  p2p                   P2P daemon listener reload and mailbox compaction");
    println!("  update                Check, apply, and rebuild repository updates");
    println!("  provision             Package prerequisite system provisioning");
    println!("  import                Import legacy DLabsOS install (env, DB split, P2P, keys, packages)");
    println!();
    println!("Server Options:");
    println!("  --profile <dev|production> Run with specific configuration profile");
    println!("  --config <path>            Explicit path to server configuration TOML");
    println!("  --bind <ip>                Address to bind server listener to (default: 127.0.0.1, or DLABS_HOST)");
    println!("  --no-sidecars              Run without the package daemon supervisor (also DLABS_NO_SIDECARS=1)");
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
            "key" => return key_cli::handle_key_command(&args[2..]).await,
            "key:issue" => return key_cli::handle_issue(&args[2..]).await,
            "p2p" => return p2p_cli::handle_p2p_command(&args[2..]).await,
            "update" => return update_cli::handle_update_command(&args[2..]).await,
            "update:check" => return update_cli::handle_check(&args[2..]).await,
            "update:apply" => return update_cli::handle_apply(&args[2..]).await,
            "update:rebuild" => return update_cli::handle_rebuild_cmd(&args[2..]).await,
            "provision" => return provision_cli::handle_provision_command(&args[2..]).await,
            "import" => return import_cli::handle_import_command(&args[2..]).await,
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
    let mut config = match Config::load(profile_opt, config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::from(1);
        }
    };

    let _ = tracing_subscriber::fmt()
        .with_env_filter(&config.log_level)
        .try_init();

    if !config.adopt_package_workspace_root() {
        tracing::warn!(
            configured_workspace_root = %config.workspace_root.display(),
            "Could not find package workspace root containing plugins/; keeping configured workspace_root"
        );
    }

    if print_config {
        print_resolved_config(&config);
        return ExitCode::SUCCESS;
    }
    if let Err(e) = config.ensure_secrets() {
        eprintln!("Failed to provision node secrets: {e}");
        return ExitCode::FAILURE;
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(&config.log_level)
        .try_init();

    // A default 256/1024-descriptor soft limit is exhausted by the P2P node and package hosts.
    if let Err(e) = dlabs_supervisor::raise_file_limit() {
        tracing::warn!(error = %e, "Could not raise the open-file limit");
    }

    // 1. Bind core gateway listener
    let bind_host = bind_host_opt
        .or_else(|| std::env::var("DLABS_HOST").ok())
        .or_else(|| std::env::var("DLABS_BIND").ok())
        .unwrap_or_else(|| "127.0.0.1".to_string());
    let bind_addr = format!("{}:{}", bind_host, config.ports.core);
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind to {bind_addr}: {e}");
            return ExitCode::from(1);
        }
    };

    println!(
        "DLabsOS core server running on http://{} (profile: {})",
        bind_addr, config.profile
    );

    let data_dir = &config.data_dir;
    if let Err(e) = tokio::fs::create_dir_all(data_dir).await {
        eprintln!("Failed to create data directory {}: {e}", data_dir.display());
        return ExitCode::FAILURE;
    }

    let db_path = config.core_db_path();
    let pool = match DbPool::connect(&db_path).await {
        Ok(pool) => pool,
        Err(e) => {
            eprintln!("Failed to open core database {}: {e}", db_path.display());
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = migrate(&pool).await {
        eprintln!("Failed to migrate core database {}: {e}", db_path.display());
        return ExitCode::FAILURE;
    }

    let event_bus = Arc::new(EventBus::new(100));
    let p2p_node = match dlabs_core::start_p2p_node(&config).await {
        Ok(node) => Arc::new(node),
        Err(e) => {
            eprintln!("Failed to start embedded P2P node: {e}");
            return ExitCode::FAILURE;
        }
    };
    let realtime = match dlabs_http::realtime::start_realtime_service(&config).await {
        Ok(handle) => Some(handle),
        Err(e) => {
            eprintln!("Realtime server not started (live updates fall back to polling): {e}");
            None
        }
    };
    let broadcaster = realtime.as_ref().map(|handle| Arc::clone(&handle.broadcaster));
    let plugin_manager = match initialize_plugin_host(
        &config,
        &pool,
        Arc::clone(&event_bus),
        Arc::clone(&p2p_node),
        broadcaster.clone(),
    )
    .await
    {
        Ok(manager) => manager,
        Err(e) => {
            eprintln!("Failed to initialize plugin host: {e}");
            return ExitCode::FAILURE;
        }
    };
    let supervisor = if no_sidecars {
        None
    } else {
        match dlabs_core::start_supervisor_service(&config).await {
            Ok(handle) => Some(handle),
            Err(e) => {
                eprintln!("Package daemon supervisor not started (daemons will not run): {e}");
                None
            }
        }
    };
    let mut state = AppState::new()
        .with_config(Arc::new(config.clone()))
        .with_db_pool(pool)
        .with_event_bus(event_bus)
        .with_p2p_node(Arc::clone(&p2p_node))
        .with_plugin_manager(plugin_manager);
    if !no_sidecars {
        // A supervisor that failed to bind may still be another runner answering on the configured port.
        state = state.with_runner(supervisor.as_ref().map_or_else(
            || dlabs_core::RunnerClient::from_config(&config),
            dlabs_core::RunnerClient::from_handle,
        ));
    }
    if let Some(broadcaster) = broadcaster {
        state = state.with_broadcaster(broadcaster);
    }
    state.load_ai_config().await;
    let state = dlabs_http::agent_mesh::start(state).await;
    let package_runtime = dlabs_http::plugin_runtime::start_package_runtime(&state).await;
    let app = create_app(state);
    let metrics = match dlabs_core::start_metrics_service(&config).await {
        Ok(handle) => Some(handle),
        Err(e) => {
            eprintln!("Metrics service not started: {e}");
            None
        }
    };
    let terminal = match dlabs_core::start_pty_service(&config).await {
        Ok(handle) => Some(handle),
        Err(e) => {
            eprintln!("Terminal service not started: {e}");
            None
        }
    };
    let agent = match dlabs_core::start_agent_service(&config, None).await {
        Ok(handle) => Some(handle),
        Err(e) => {
            eprintln!("Agent runtime not started: {e}");
            None
        }
    };
    // 2. Graceful shutdown handler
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
    if let Some(handle) = supervisor {
        handle.shutdown().await;
    }
    if let Some(handle) = metrics {
        handle.shutdown().await;
    }
    if let Some(handle) = terminal {
        handle.shutdown().await;
    }
    if let Some(handle) = agent {
        handle.shutdown();
    }
    package_runtime.shutdown();
    if let Some(handle) = realtime {
        handle.shutdown();
    }
    p2p_node.shutdown().await;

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
}
