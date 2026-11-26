//! Daemon management CLI (`dlabs-server daemon ...`): upstream `DaemonSyncCommand` / `DaemonBuildCommand` over the
//! in-process supervisor.

#![allow(clippy::print_stdout)]

use dlabs_config::Config;
use dlabs_core::{RunnerClient, Unit, build_unit, scan_manifests};
use std::process::ExitCode;

pub async fn handle_daemon_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    let config = match Config::load(None, None) {
        Ok(mut config) => {
            config.adopt_package_workspace_root();
            config
        }
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::FAILURE;
        }
    };
    let opts = Options::parse(&args[1..]);

    match args[0].as_str() {
        "sync" => handle_sync(&config, &opts).await,
        "build" => handle_build(&config, &opts).await,
        other => {
            eprintln!("Unknown daemon command: '{other}'");
            eprintln!("Run 'dlabs-server daemon --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Daemon Manager CLI");
    println!();
    println!("Usage: dlabs-server daemon <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  sync                  Make the running supervisor re-read package manifests");
    println!("  build                 Build daemon artifacts from manifest declarations");
    println!("  help                  Show this help message");
    println!();
    println!("Options:");
    println!("  --slug <SLUG>         Limit to the given slug (repeatable)");
    println!("  --force               Rebuild artifacts even if present on disk");
    println!("  --dry-run             List the declared units without touching the supervisor");
}

#[derive(Debug, Default)]
struct Options {
    slugs: Vec<String>,
    force: bool,
    dry_run: bool,
}

impl Options {
    fn parse(args: &[String]) -> Self {
        let mut opts = Self::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--dry-run" => opts.dry_run = true,
                "--force" => opts.force = true,
                "--slug" if i + 1 < args.len() => {
                    i += 1;
                    opts.slugs.push(args[i].clone());
                }
                arg => {
                    if let Some(slug) = arg.strip_prefix("--slug=") {
                        opts.slugs.push(slug.to_string());
                    }
                }
            }
            i += 1;
        }
        opts
    }

    fn wants(&self, slug: &str) -> bool {
        self.slugs.is_empty() || self.slugs.iter().any(|s| s == slug)
    }
}

fn declared_units(config: &Config) -> Vec<Unit> {
    scan_manifests(&config.workspace_root, &config.package_roots().to_vec()).units
}

async fn handle_sync(config: &Config, opts: &Options) -> ExitCode {
    println!("Synchronizing daemon units...");
    if opts.dry_run {
        println!("  (dry-run: the supervisor is not touched)");
        for unit in declared_units(config).iter().filter(|u| opts.wants(&u.slug)) {
            println!("  {}: declared ({})", unit.slug, unit.manifest_path.display());
        }
        return ExitCode::SUCCESS;
    }

    let runner = RunnerClient::from_config(config);
    if !runner.installed() {
        eprintln!("No daemon supervisor on this node; package daemons start with dlabs-server or the desktop app (without --no-sidecars).");
        return ExitCode::FAILURE;
    }
    match runner.reload().await {
        Ok(units) => {
            let shown: Vec<_> = units.iter().filter(|u| opts.wants(u["slug"].as_str().unwrap_or(""))).collect();
            if shown.is_empty() {
                println!("No daemons to sync.");
            }
            for unit in shown {
                println!("  {}: {}", unit["slug"].as_str().unwrap_or("-"), unit["status"].as_str().unwrap_or("unknown"));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn handle_build(config: &Config, opts: &Options) -> ExitCode {
    let declared = declared_units(config);
    let unknown: Vec<&String> = opts.slugs.iter().filter(|s| !declared.iter().any(|u| &&u.slug == s)).collect();
    if !unknown.is_empty() {
        let names: Vec<&str> = unknown.iter().map(|s| s.as_str()).collect();
        eprintln!("Slug not declared by any manifest: {}", names.join(", "));
        return ExitCode::FAILURE;
    }

    let selected: Vec<&Unit> = declared.iter().filter(|u| opts.wants(&u.slug)).collect();
    if selected.is_empty() {
        println!("No daemons declared.");
        return ExitCode::SUCCESS;
    }

    let mut failed = false;
    for unit in selected {
        match build_unit(unit, opts.force).await {
            Ok(true) => println!("  {}: built", unit.slug),
            Ok(false) if unit.build.is_empty() => println!("  {}: nothing to build", unit.slug),
            Ok(false) => println!("  {}: already built", unit.slug),
            Err(e) => {
                failed = true;
                eprintln!("  {}: {e}", unit.slug);
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}
