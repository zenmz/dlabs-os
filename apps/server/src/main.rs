//! DLabsOS headless server binary.

#![allow(clippy::print_stdout)]

use dlabs_config::{Config, Profile};
use dlabs_http::{AppState, create_app, run_server};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut profile_opt: Option<Profile> = None;
    let mut config_path_opt: Option<PathBuf> = None;
    let mut print_config = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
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
                println!();
                println!("Options:");
                println!("  --profile <dev|production>   Set runtime profile");
                println!("  --config <path>              Path to custom config.toml");
                println!("  --print-config               Print resolved configuration and exit");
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

    let bind_addr = format!("127.0.0.1:{}", config.ports.core);
    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind to {bind_addr}: {e}");
            return ExitCode::from(1);
        }
    };

    println!(
        "DLabsOS server running on http://{} (profile: {})",
        bind_addr, config.profile
    );
    println!(
        "Strangler proxy forwarding unported routes to legacy backend at 127.0.0.1:{}",
        config.ports.legacy
    );

    let forwarder = Arc::new(LegacyForwarder::new(config.ports.legacy));
    let ownership = Arc::new(OwnershipMap::default_embedded());

    let state = AppState {
        forwarder,
        ownership,
        legacy_port: config.ports.legacy,
        force_legacy: config.legacy.force_legacy.clone(),
    };

    let app = create_app(state);

    if let Err(e) = run_server(listener, app).await {
        eprintln!("Server error: {e}");
        return ExitCode::from(1);
    }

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
