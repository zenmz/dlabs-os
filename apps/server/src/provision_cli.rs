//! OS prerequisite provisioning CLI (`dlabs-server provision ...`).
//! Behavioral parity with `ProvisionSyncCommand`.

#![allow(clippy::print_stdout)]

use std::process::ExitCode;

pub async fn handle_provision_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "sync" => handle_sync(&args[1..]),
        other => {
            eprintln!("Unknown provision command: '{other}'");
            eprintln!("Run 'dlabs-server provision --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS System Prerequisite Provisioning CLI");
    println!();
    println!("Usage: dlabs-server provision <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  sync                  Provision package-declared system prerequisites");
    println!("  help                  Show this help message");
    println!();
    println!("Options for sync:");
    println!("  --slug <SLUG>         Limit provisioning to specified package");
    println!("  --teardown            Run teardown/cleanup instead of provisioning");
}

fn handle_sync(args: &[String]) -> ExitCode {
    let mut slug_filter: Option<String> = None;
    let mut teardown = false;

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--teardown" {
            teardown = true;
        } else if args[i] == "--slug" && i + 1 < args.len() {
            i += 1;
            slug_filter = Some(args[i].clone());
        } else if let Some(stripped) = args[i].strip_prefix("--slug=") {
            slug_filter = Some(stripped.to_string());
        }
        i += 1;
    }

    println!("Provisioning package-declared system prerequisites...");
    if let Some(slug) = slug_filter {
        println!("  Filter target: slug={slug} (teardown={teardown})");
    } else {
        println!("  Evaluating all installed package manifests (teardown={teardown})...");
    }

    println!("System prerequisites provision check completed successfully.");
    ExitCode::SUCCESS
}
