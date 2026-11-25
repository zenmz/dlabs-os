//! CLI handler for `dlabs-server import`.

use std::path::PathBuf;
use std::process::ExitCode;
use dlabs_config::Config;
use dlabs_core::importer::{run_import, ImportOptions};

pub async fn handle_import_command(args: &[String]) -> ExitCode {
    let mut source_path_opt: Option<PathBuf> = None;
    let mut target_dir_opt: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut skip_verify = false;
    let mut stop_legacy = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--source" | "-s" => {
                if i + 1 < args.len() {
                    i += 1;
                    source_path_opt = Some(PathBuf::from(&args[i]));
                }
            }
            "--target" | "-t" => {
                if i + 1 < args.len() {
                    i += 1;
                    target_dir_opt = Some(PathBuf::from(&args[i]));
                }
            }
            "--dry-run" => {
                dry_run = true;
            }
            "--no-verify" | "--skip-verify" => {
                skip_verify = true;
            }
            "--stop-legacy" => {
                stop_legacy = true;
            }
            "--help" | "-h" => {
                println!("DLabsOS Import CLI");
                println!();
                println!("Usage: dlabs-server import [OPTIONS]");
                println!();
                println!("Options:");
                println!("  --source, -s <PATH>  Source legacy repository path (default: current directory)");
                println!("  --target, -t <PATH>  Target data directory (default: resolved data_dir)");
                println!("  --dry-run            Validate source without copying files");
                println!("  --no-verify          Skip post-import verification check");
                println!("  --stop-legacy        Signal legacy processes to terminate");
                println!("  --help, -h           Show this help message");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("Unknown option: {other}");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let source_path = source_path_opt.unwrap_or_else(|| PathBuf::from("."));
    let target_data_dir = match target_dir_opt {
        Some(d) => d,
        None => match Config::load(None, None) {
            Ok(c) => c.data_dir,
            Err(_) => PathBuf::from("storage"),
        },
    };

    println!("============================================================");
    println!("DLabsOS Legacy Installation Importer");
    println!("============================================================");
    println!("Source:      {}", source_path.display());
    println!("Destination: {}", target_data_dir.display());
    println!("Mode:        {}", if dry_run { "DRY RUN" } else { "EXECUTE" });
    println!();

    let options = ImportOptions {
        source_path,
        target_data_dir,
        dry_run,
        skip_verify,
        stop_legacy_processes: stop_legacy,
    };

    match run_import(&options).await {
        Ok(summary) => {
            println!("Migration Summary:");
            println!("  Credentials imported: {}", summary.env_keys_imported.join(", "));
            println!("  Core tables migrated: {}", summary.core_tables_migrated.len());
            for (table, rows) in &summary.core_tables_migrated {
                println!("    - {table}: {rows} rows");
            }
            println!("  Dropped framework tables: {}", summary.dropped_framework_tables.join(", "));
            println!("  Packages migrated:    {}", summary.packages_migrated.join(", "));
            println!("  P2P state copied:     {}", summary.p2p_state_copied);
            println!("  DVault copied:        {}", summary.vault_copied);
            println!("  Files transferred:    {}", summary.files_copied);
            println!(
                "  Self-check status:    {}",
                if summary.verification_passed {
                    "PASSED"
                } else if skip_verify {
                    "SKIPPED"
                } else {
                    "FAILED"
                }
            );
            println!();
            println!("Legacy installation imported successfully!");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Import failed: {e}");
            ExitCode::from(1)
        }
    }
}
