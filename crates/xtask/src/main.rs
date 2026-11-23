//! Automation and maintenance tasks for DLabsOS.

#![allow(clippy::print_stdout)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.is_empty() {
        print_help();
        return ExitCode::from(1);
    }

    match args[0].as_str() {
        "dev-legacy-env" => {
            if let Err(e) = run_dev_legacy_env(&args[1..]) {
                eprintln!("Error generating dev legacy env: {e}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        "--help" | "-h" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        unknown => {
            eprintln!("Unknown task: {unknown}");
            print_help();
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS xtask runner");
    println!();
    println!("Usage: cargo xtask <COMMAND> [OPTIONS]");
    println!();
    println!("Commands:");
    println!(
        "  dev-legacy-env    Generate a .env configured for dev profile sidecars (+10000 ports)"
    );
    println!("  help              Show this help message");
}

fn run_dev_legacy_env(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut from_path: Option<PathBuf> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut stdout_only = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--from" => {
                if i + 1 < args.len() {
                    i += 1;
                    from_path = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--from=") => {
                from_path = Some(PathBuf::from(&arg["--from=".len()..]));
            }
            "--out" => {
                if i + 1 < args.len() {
                    i += 1;
                    out_path = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--out=") => {
                out_path = Some(PathBuf::from(&arg["--out=".len()..]));
            }
            "--stdout" => {
                stdout_only = true;
            }
            _ => {}
        }
        i += 1;
    }

    let template_file = from_path.unwrap_or_else(|| {
        if Path::new(".env").is_file() {
            PathBuf::from(".env")
        } else {
            PathBuf::from(".env.example")
        }
    });

    if !template_file.is_file() {
        return Err(format!("Template file not found: {}", template_file.display()).into());
    }

    let content = std::fs::read_to_string(&template_file)?;
    let dev_env = transform_env_to_dev(&content);

    if stdout_only {
        print!("{dev_env}");
        return Ok(());
    }

    let target_file = out_path.unwrap_or_else(|| {
        let dev_worktree = Path::new("../core-rust-dev");
        if dev_worktree.is_dir() {
            dev_worktree.join(".env")
        } else {
            PathBuf::from(".env.dev")
        }
    });

    if let Some(parent) = target_file.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::write(&target_file, &dev_env)?;
    println!(
        "Wrote dev legacy environment from {} to {}",
        template_file.display(),
        target_file.display()
    );
    Ok(())
}

fn transform_env_to_dev(input: &str) -> String {
    let dev_mappings: [(&str, &str); 10] = [
        ("APP_URL", "http://localhost:15758"),
        ("SERVER_PORT", "15760"),
        ("REVERB_PORT", "18081"),
        ("REVERB_SERVER_PORT", "18081"),
        ("P2P_DAEMON_BASE", "http://127.0.0.1:13040"),
        ("P2P_DAEMON_BASE_PUBLIC", "http://127.0.0.1:13040"),
        ("DRUNNER_URL", "http://127.0.0.1:13034"),
        ("METRICS_DAEMON_BASE", "http://127.0.0.1:13030"),
        ("METRICS_DAEMON_BASE_PUBLIC", "http://127.0.0.1:13030"),
        ("AICHAT_MCP_URL", "http://127.0.0.1:15758/mcp/dlabs"),
    ];

    let mut applied_keys = HashSet::new();
    let mut lines = Vec::new();

    for line in input.lines() {
        let trimmed = line.trim();
        let mut replaced = false;

        for (key, dev_val) in dev_mappings {
            let prefix = format!("{key}=");
            let comment_prefix = format!("# {key}=");
            if trimmed.starts_with(&prefix) || trimmed.starts_with(&comment_prefix) {
                lines.push(format!("{key}={dev_val}"));
                applied_keys.insert(key);
                replaced = true;
                break;
            }
        }

        if !replaced {
            lines.push(line.to_string());
        }
    }

    lines.push(String::new());
    lines.push("# --- Dev Profile Overrides (DLabsOS Rust Strangler Proxy) ---".to_string());
    for (key, dev_val) in dev_mappings {
        if !applied_keys.contains(key) {
            lines.push(format!("{key}={dev_val}"));
        }
    }

    lines.join("\n") + "\n"
}
