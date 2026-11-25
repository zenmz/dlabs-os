//! Environment initialization CLI (`dlabs-server env ...`).
//! Byte-for-byte behavioral parity with `EnvInitCommand`.

#![allow(clippy::print_stdout)]

use rand::RngCore;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

pub async fn handle_env_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "init" => handle_init(&args[1..]).await,
        other => {
            eprintln!("Unknown env command: '{other}'");
            eprintln!("Run 'dlabs-server env --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Environment CLI");
    println!();
    println!("Usage: dlabs-server env <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  init                  Fill required .env keys on a fresh install (idempotent)");
    println!("  help                  Show this help message");
    println!();
    println!("Options for init:");
    println!("  --port <PORT>         HTTP port used to derive APP_URL (default: 5758)");
    println!("  --path <PATH>         Location of target .env file (default: ./.env)");
    println!("  --dry-run             Report what would be filled without writing to disk");
}

fn random_hex(bytes_count: usize) -> String {
    let mut bytes = vec![0u8; bytes_count];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn random_int_str(min: u32, max: u32) -> String {
    use rand::Rng;
    let val = rand::rng().random_range(min..=max);
    val.to_string()
}

pub async fn handle_init(args: &[String]) -> ExitCode {
    let mut port: u16 = 5758;
    let mut custom_path: Option<PathBuf> = None;
    let mut dry_run = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => dry_run = true,
            "--port" => {
                if i + 1 < args.len() {
                    i += 1;
                    if let Ok(p) = args[i].parse::<u16>() {
                        port = p;
                    }
                }
            }
            arg if arg.starts_with("--port=") => {
                if let Ok(p) = arg["--port=".len()..].parse::<u16>() {
                    port = p;
                }
            }
            "--path" => {
                if i + 1 < args.len() {
                    i += 1;
                    custom_path = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--path=") => {
                custom_path = Some(PathBuf::from(&arg["--path=".len()..]));
            }
            _ => {}
        }
        i += 1;
    }

    let target_path = custom_path.unwrap_or_else(|| PathBuf::from(".env"));
    let example_path = target_path
        .parent()
        .map(|p| p.join(".env.example"))
        .filter(|p| p.is_file())
        .or_else(|| {
            let direct = PathBuf::from(".env.example");
            if direct.is_file() {
                Some(direct)
            } else {
                let parent_example = PathBuf::from("../../.env.example");
                if parent_example.is_file() {
                    Some(parent_example)
                } else {
                    None
                }
            }
        })
        .unwrap_or_else(|| PathBuf::from(".env.example"));

    if !target_path.is_file() {
        if !example_path.is_file() {
            eprintln!("Neither .env nor .env.example exists — nothing to base on.");
            return ExitCode::from(1);
        }

        if !dry_run
            && let Err(e) = fs::copy(&example_path, &target_path)
        {
            eprintln!("Failed to copy .env.example to {}: {e}", target_path.display());
            return ExitCode::from(1);
        }
        println!("  .env created from .env.example");
    }

    let read_path = if target_path.is_file() {
        &target_path
    } else {
        &example_path
    };

    let mut content = match fs::read_to_string(read_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to read env content from {}: {e}", read_path.display());
            return ExitCode::from(1);
        }
    };

    let example_content = fs::read_to_string(&example_path).unwrap_or_default();

    let mut default_values: HashMap<&str, String> = HashMap::new();
    default_values.insert("APP_URL", format!("http://127.0.0.1:{port}"));
    default_values.insert("REVERB_APP_ID", random_int_str(1_000_000, 9_999_999));
    default_values.insert("REVERB_APP_KEY", random_hex(10));
    default_values.insert("REVERB_APP_SECRET", random_hex(10));
    default_values.insert("AICHAT_MCP_TOKEN", random_hex(16));

    let mut filled_keys = Vec::new();

    for (k, new_val) in default_values {
        if is_configured(&content, &example_content, k) {
            continue;
        }

        content = set_key(&content, k, &new_val);
        filled_keys.push(k);
    }

    if filled_keys.is_empty() {
        println!("All required keys are already set — nothing changed.");
        return ExitCode::SUCCESS;
    }

    println!("  filled: {}", filled_keys.join(", "));

    if dry_run {
        println!("(dry-run — .env untouched)");
        return ExitCode::SUCCESS;
    }

    if let Err(e) = fs::write(&target_path, content) {
        eprintln!("Failed to write updated .env to {}: {e}", target_path.display());
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}

fn read_key(content: &str, key: &str) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key)
            && let Some(val) = rest.strip_prefix('=')
        {
            return val.trim_matches(|c| c == ' ' || c == '\t' || c == '"' || c == '\'').to_string();
        }
    }
    String::new()
}

fn is_configured(content: &str, example_content: &str, key: &str) -> bool {
    let current = read_key(content, key);
    if current.is_empty() {
        return false;
    }
    let default_val = read_key(example_content, key);
    current != default_val
}

fn set_key(content: &str, key: &str, val: &str) -> String {
    let mut found = false;
    let mut lines = Vec::new();
    let prefix = format!("{key}=");

    for line in content.lines() {
        if line.trim_start().starts_with(&prefix) {
            lines.push(format!("{key}={val}"));
            found = true;
        } else {
            lines.push(line.to_string());
        }
    }

    if !found {
        lines.push(format!("{key}={val}"));
    }

    let mut res = lines.join("\n");
    if !res.ends_with('\n') {
        res.push('\n');
    }
    res
}
