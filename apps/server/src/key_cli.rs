//! KeyVault key issuance and management CLI (`dlabs-server key issue ...` / `dlabs-server key:issue ...`).
//! Byte-compatible port of upstream `App\KeyVault\Console\Commands\KeyIssueCommand`.

#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::fs;
use std::io::{self, BufRead};
use std::path::PathBuf;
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
    println!("  --passphrase <PASS>   Supply passphrase non-interactively (min 14 chars or 5 words)");
    println!("  --storage <DIR>       Explicit storage directory for licensing/keys");
    println!("  --network <ID>        Network ID (default: dlabsos-production-v1)");
    println!("  --force               Overwrite existing envelope");
}

pub async fn handle_issue(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    let role = &args[0];
    if !ALLOWED_ROLES.contains(&role.as_str()) {
        eprintln!(
            "Role tidak dikenal. Pilihan: {}",
            ALLOWED_ROLES.join(", ")
        );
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
                if i + 1 < args.len() {
                    passphrase_opt = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--storage" => {
                if i + 1 < args.len() {
                    storage_opt = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            "--network" => {
                if i + 1 < args.len() {
                    network_id = args[i + 1].clone();
                    i += 1;
                }
            }
            "--force" => {
                force = true;
            }
            _ => {}
        }
        i += 1;
    }

    let storage_dir = match storage_opt {
        Some(dir) => dir,
        None => match dlabs_config::Config::load(None, None) {
            Ok(config) => config.storage_dir(),
            Err(_) => PathBuf::from("storage"),
        },
    };

    let envelope_path = KeyVaultPaths::envelope(&storage_dir, role);
    let attempts_path = KeyVaultPaths::attempts(&storage_dir, role);

    if envelope_path.exists() {
        if !force {
            eprintln!(
                "Envelope role \"{}\" sudah ada. Pakai `key:rewrap` (ganti passphrase) atau `key:rotate` (ganti key).",
                role
            );
            return ExitCode::FAILURE;
        }
        let _ = fs::remove_file(&envelope_path);
    }

    let passphrase = match passphrase_opt {
        Some(pass) => pass,
        None => {
            let stdin = io::stdin();
            let mut line = String::new();
            if stdin.lock().read_line(&mut line).is_err() {
                eprintln!("Failed to read passphrase from stdin.");
                return ExitCode::FAILURE;
            }
            line.trim_end_matches(['\r', '\n']).to_string()
        }
    };

    if !passphrase_meets_policy(&passphrase) {
        eprintln!("Passphrase terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.");
        return ExitCode::FAILURE;
    }

    if let Some(parent) = envelope_path.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            eprintln!("Gagal membuat direktori keys: {e}");
            return ExitCode::FAILURE;
        }
    }

    let vault = HotKeyVault::new(
        role.clone(),
        network_id,
        envelope_path.clone(),
        Arc::from(MachineIdResolver::detect()),
        FailedAttemptTracker::new(attempts_path),
    );

    let envelope = match vault.generate(&passphrase) {
        Ok(env) => env,
        Err(e) => {
            eprintln!("Gagal membuat envelope: {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("Key role \"{role}\" berhasil digenerate.");
    println!("Public key: {}", envelope.public_key);
    println!("Envelope: {}", envelope_path.display());
    println!("Passphrase TIDAK disimpan di mana pun — catat di password manager terpisah. Kalau hilang, key ini tak bisa dipulihkan (bukan machine-loss recovery, lihat `key:rotate`).");

    ExitCode::SUCCESS
}
