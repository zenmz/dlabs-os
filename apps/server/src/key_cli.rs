//! KeyVault key issuance and management CLI (`dlabs-server key issue ...` / `dlabs-server key:issue ...`).

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;
use std::process::ExitCode;
use std::sync::Arc;

use dlabs_keyvault::{
    FailedAttemptTracker, HotKeyVault, KeyVaultPaths, MachineIdResolver, passphrase_meets_policy,
};
use dlabs_licensing::domain_separation::NETWORK_ID;

const ALLOWED_ROLES: &[&str] = &[
    "operational-admin",
    "reseller",
    "release-signer",
    "buyer",
    "merchant",
];

pub async fn handle_key_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "issue" => handle_issue(&args[1..]).await,
        other => {
            eprintln!("Unknown key command: '{other}'");
            eprintln!("Run 'dlabs-server key --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS KeyVault Administration CLI");
    println!();
    println!("Usage: dlabs-server key <command> [OPTIONS]");
    println!("       dlabs-server key:issue <role> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  issue <role>          Generate a new hot-key envelope (Argon2id+XChaCha20-Poly1305, machine-bound)");
    println!("  help                  Show this help message");
    println!();
    println!("Allowed roles: {}", ALLOWED_ROLES.join(", "));
    println!();
    println!("Options for issue:");
    println!("  --storage <DIR>       Explicit storage directory for licensing/keys");
    println!("  --network <ID>        Network ID (must match runtime '{NETWORK_ID}')");
    println!("  --force               Overwrite an existing envelope after validating inputs");
    println!("  --passphrase <PASS>   Supply passphrase on CLI (deprecated; exposes secret to ps; prefer stdin)");
    println!();
    println!("By default, issue reads the passphrase from stdin (disabling echo and prompting twice on a TTY).");
}

struct EchoGuard {
    #[cfg(unix)]
    restored: bool,
}

impl EchoGuard {
    fn suppress_if_tty() -> Self {
        #[cfg(unix)]
        if io::stdin().is_terminal() {
            let _ = Command::new("stty").arg("-echo").status();
            return Self { restored: false };
        }
        #[cfg(unix)]
        {
            Self { restored: true }
        }
        #[cfg(not(unix))]
        {
            Self {}
        }
    }
}

impl Drop for EchoGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if !self.restored {
            let _ = Command::new("stty").arg("echo").status();
            self.restored = true;
        }
    }
}

fn read_passphrase_from_stdin() -> Result<String, String> {
    let stdin = io::stdin();
    let is_tty = stdin.is_terminal();
    let _guard = EchoGuard::suppress_if_tty();
    let mut lock = stdin.lock();

    if is_tty {
        print!("Enter passphrase: ");
        let _ = io::stdout().flush();
    }
    let mut first = String::new();
    lock.read_line(&mut first)
        .map_err(|e| format!("Failed to read passphrase from stdin: {e}"))?;
    if is_tty {
        println!();
    }
    let first = first.trim_end_matches(['\r', '\n']).to_string();

    if is_tty {
        print!("Confirm passphrase: ");
        let _ = io::stdout().flush();
        let mut second = String::new();
        lock.read_line(&mut second)
            .map_err(|e| format!("Failed to read passphrase confirmation from stdin: {e}"))?;
        println!();
        let second = second.trim_end_matches(['\r', '\n']);
        if first != second {
            return Err("Passphrases do not match.".to_string());
        }
    } else {
        let mut second = String::new();
        if let Ok(n) = lock.read_line(&mut second)
            && n > 0
        {
            let second = second.trim_end_matches(['\r', '\n']);
            if first != second {
                return Err("Passphrases do not match.".to_string());
            }
        }
    }

    Ok(first)
}

pub async fn handle_issue(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    let role = &args[0];
    if !ALLOWED_ROLES.contains(&role.as_str()) {
        eprintln!("Unknown role '{role}'. Allowed roles: {}", ALLOWED_ROLES.join(", "));
        return ExitCode::FAILURE;
    }

    let mut passphrase_opt: Option<String> = None;
    let mut storage_opt: Option<PathBuf> = None;
    let mut network_id = NETWORK_ID.to_string();
    let mut force = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--passphrase" => {
                if i + 1 >= args.len() {
                    eprintln!("Option '--passphrase' requires a value.");
                    return ExitCode::FAILURE;
                }
                passphrase_opt = Some(args[i + 1].clone());
                i += 1;
            }
            "--storage" => {
                if i + 1 >= args.len() {
                    eprintln!("Option '--storage' requires a value.");
                    return ExitCode::FAILURE;
                }
                storage_opt = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            "--network" => {
                if i + 1 >= args.len() {
                    eprintln!("Option '--network' requires a value.");
                    return ExitCode::FAILURE;
                }
                network_id = args[i + 1].clone();
                i += 1;
            }
            "--force" => {
                force = true;
            }
            unknown => {
                eprintln!("Unknown argument: '{unknown}'");
                return ExitCode::FAILURE;
            }
        }
        i += 1;
    }

    if network_id != NETWORK_ID {
        eprintln!("Unsupported network '{network_id}'; runtime only unlocks '{NETWORK_ID}'.");
        return ExitCode::FAILURE;
    }

    let storage_dir = match storage_opt {
        Some(dir) => dir,
        None => match dlabs_config::Config::load(None, None) {
            Ok(config) => config.storage_dir(),
            Err(e) => {
                eprintln!("Failed to load configuration for storage directory: {e}");
                return ExitCode::FAILURE;
            }
        },
    };

    let envelope_path = KeyVaultPaths::envelope(&storage_dir, role);
    let attempts_path = KeyVaultPaths::attempts(&storage_dir, role);

    if envelope_path.exists() && !force {
        eprintln!(
            "Envelope for role \"{role}\" already exists at {}. Pass --force to replace it.",
            envelope_path.display()
        );
        return ExitCode::FAILURE;
    }

    let passphrase = match passphrase_opt {
        Some(pass) => {
            eprintln!("Warning: --passphrase exposes the secret on the command line; prefer piping via stdin.");
            pass
        }
        None => match read_passphrase_from_stdin() {
            Ok(pass) => pass,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        },
    };

    if !passphrase_meets_policy(&passphrase) {
        eprintln!("Passphrase is too weak — minimum 14 characters or 5 space-separated words.");
        return ExitCode::FAILURE;
    }

    if let Some(parent) = envelope_path.parent()
        && let Err(e) = fs::create_dir_all(parent)
    {
        eprintln!("Failed to create keys directory: {e}");
        return ExitCode::FAILURE;
    }

    let vault = HotKeyVault::new(
        role.clone(),
        network_id,
        envelope_path.clone(),
        Arc::from(MachineIdResolver::detect()),
        FailedAttemptTracker::new(attempts_path),
    );

    let envelope = match vault.generate_or_replace(&passphrase, force) {
        Ok(env) => env,
        Err(e) => {
            eprintln!("Failed to generate key envelope: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("Key for role \"{role}\" generated.");
    println!("Public key: {}", envelope.public_key);
    println!("Envelope: {}", envelope_path.display());
    println!("The passphrase is never stored anywhere — record it in a separate password manager. If lost, this key cannot be recovered.");

    ExitCode::SUCCESS
}
