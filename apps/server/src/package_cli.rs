//! Package management CLI for DLabsOS server binary (`dlabs-server package ...`).

#![allow(clippy::print_stdout)]

use dlabs_events::EventBus;
use dlabs_plugin_host::installer::{
    InstallOptions, PackageError, PackageInstaller, PermissionDiff,
};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

pub async fn handle_package_command(args: &[String]) -> ExitCode {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "install" => handle_install(&args[1..]).await,
        "uninstall" => handle_uninstall(&args[1..]).await,
        "pack" => handle_pack(&args[1..]),
        "inspect" => handle_inspect(&args[1..]),
        other => {
            eprintln!("Unknown package command: '{other}'");
            eprintln!("Run 'dlabs-server package --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Package Manager CLI");
    println!();
    println!("Usage: dlabs-server package <command> [OPTIONS]");
    println!();
    println!("Commands:");
    println!("  install <archive>     Install or upgrade a .dlpkg package archive");
    println!("  uninstall <slug>      Uninstall an installed package");
    println!("  pack <dir>            Pack a plugin or widget folder into a .dlpkg archive");
    println!("  inspect <archive>     Inspect a .dlpkg package archive and its permissions");
    println!("  help                  Show this help message");
    println!();
    println!("Install Options:");
    println!(
        "  --consent             Explicitly grant new or elevated permissions requested by the package"
    );
    println!("  --force               Force installation even if consent or check warnings occur");
    println!(
        "  --workspace <path>    Workspace root directory (defaults to current working directory)"
    );
    println!(
        "  --kernel-version <v>  Target kernel version for compatibility check (default: {})",
        dlabs_plugin_host::installer::CURRENT_KERNEL_VERSION
    );
    println!();
    println!("Uninstall Options:");
    println!("  --purge               Purge package data directory (SQLite database and state)");
    println!("  --force               Bypass non-fatal guards where possible");
    println!(
        "  --workspace <path>    Workspace root directory (defaults to current working directory)"
    );
    println!();
    println!("Pack Options:");
    println!("  --out <dir>           Directory where the generated .dlpkg file should be saved");
}

fn print_permission_diff(diff: &PermissionDiff) {
    for item in &diff.new_permissions {
        println!(
            "  - [{}] {} (danger: {})",
            item.category, item.title, item.danger
        );
        if !item.detail.is_empty() {
            println!("    {}", item.detail);
        }
    }
}

async fn handle_install(args: &[String]) -> ExitCode {
    let mut archive_path_opt: Option<PathBuf> = None;
    let mut consent = false;
    let mut force = false;
    let mut workspace_opt: Option<PathBuf> = None;
    let mut kernel_version = dlabs_plugin_host::installer::CURRENT_KERNEL_VERSION.to_string();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--consent" => consent = true,
            "--force" => force = true,
            "--workspace" => {
                if i + 1 < args.len() {
                    i += 1;
                    workspace_opt = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--workspace=") => {
                workspace_opt = Some(PathBuf::from(&arg["--workspace=".len()..]));
            }
            "--kernel-version" => {
                if i + 1 < args.len() {
                    i += 1;
                    kernel_version = args[i].clone();
                }
            }
            arg if arg.starts_with("--kernel-version=") => {
                kernel_version = arg["--kernel-version=".len()..].to_string();
            }
            arg if !arg.starts_with('-') && archive_path_opt.is_none() => {
                archive_path_opt = Some(PathBuf::from(arg));
            }
            other => {
                eprintln!("Unknown argument: {other}");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let Some(archive_path) = archive_path_opt else {
        eprintln!("Error: package archive path is required.");
        eprintln!("Usage: dlabs-server package install <archive_path> [--consent] [--force]");
        return ExitCode::from(1);
    };

    if !archive_path.exists() {
        eprintln!("Error: archive file not found: {}", archive_path.display());
        return ExitCode::from(1);
    }

    let workspace_root = workspace_opt
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let (archive, diff) =
        match PackageInstaller::inspect(&archive_path, &workspace_root, &kernel_version) {
            Ok(res) => res,
            Err(e) => {
                eprintln!("Error inspecting package archive: {e}");
                return ExitCode::from(1);
            }
        };

    if diff.has_new_permissions && !consent && !force {
        eprintln!(
            "Package '{}' requests new or elevated permissions:",
            archive.slug
        );
        print_permission_diff(&diff);
        eprintln!();
        eprintln!(
            "Consent required to proceed. Re-run with --consent to grant permissions and install."
        );
        return ExitCode::from(1);
    }

    let bus = Arc::new(EventBus::new(100));
    let opts = InstallOptions {
        force,
        consent_granted: consent,
        kernel_version: &kernel_version,
        event_bus: Some(&bus),
    };

    match PackageInstaller::install(&archive_path, &workspace_root, opts).await {
        Ok(report) => {
            println!(
                "Successfully installed {} '{}' (v{}) into '{}'",
                report.package_type, report.slug, report.version, report.folder_name
            );
            ExitCode::SUCCESS
        }
        Err(PackageError::ConsentRequired(diff)) => {
            eprintln!(
                "Package '{}' requests new or elevated permissions:",
                archive.slug
            );
            print_permission_diff(&diff);
            eprintln!();
            eprintln!(
                "Consent required to proceed. Re-run with --consent to grant permissions and install."
            );
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("Installation failed: {e}");
            ExitCode::from(1)
        }
    }
}

async fn handle_uninstall(args: &[String]) -> ExitCode {
    let mut slug_opt: Option<String> = None;
    let mut purge = false;
    let mut _force = false;
    let mut workspace_opt: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--purge" => purge = true,
            "--force" => _force = true,
            "--workspace" => {
                if i + 1 < args.len() {
                    i += 1;
                    workspace_opt = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--workspace=") => {
                workspace_opt = Some(PathBuf::from(&arg["--workspace=".len()..]));
            }
            arg if !arg.starts_with('-') && slug_opt.is_none() => {
                slug_opt = Some(arg.to_string());
            }
            other => {
                eprintln!("Unknown argument: {other}");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let Some(slug) = slug_opt else {
        eprintln!("Error: package slug is required.");
        eprintln!("Usage: dlabs-server package uninstall <slug> [--purge] [--force]");
        return ExitCode::from(1);
    };

    let workspace_root = workspace_opt
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let bus = Arc::new(EventBus::new(100));

    match PackageInstaller::uninstall(&slug, &workspace_root, purge, Some(&bus)).await {
        Ok(report) => {
            println!(
                "Successfully uninstalled {} '{}' (data purged: {})",
                report.package_type, report.slug, report.data_purged
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Uninstallation failed: {e}");
            ExitCode::from(1)
        }
    }
}

fn handle_pack(args: &[String]) -> ExitCode {
    let mut package_dir_opt: Option<PathBuf> = None;
    let mut out_dir_opt: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => {
                if i + 1 < args.len() {
                    i += 1;
                    out_dir_opt = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--out=") => {
                out_dir_opt = Some(PathBuf::from(&arg["--out=".len()..]));
            }
            arg if !arg.starts_with('-') && package_dir_opt.is_none() => {
                package_dir_opt = Some(PathBuf::from(arg));
            }
            other => {
                eprintln!("Unknown argument: {other}");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let Some(package_dir) = package_dir_opt else {
        eprintln!("Error: package directory is required.");
        eprintln!("Usage: dlabs-server package pack <package_dir> [--out <dir>]");
        return ExitCode::from(1);
    };

    let out_dir = out_dir_opt
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    match PackageInstaller::pack(&package_dir, &out_dir) {
        Ok(path) => {
            println!("Successfully packed archive: {}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Pack failed: {e}");
            ExitCode::from(1)
        }
    }
}

fn handle_inspect(args: &[String]) -> ExitCode {
    let mut archive_path_opt: Option<PathBuf> = None;
    let mut workspace_opt: Option<PathBuf> = None;
    let mut kernel_version = dlabs_plugin_host::installer::CURRENT_KERNEL_VERSION.to_string();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workspace" => {
                if i + 1 < args.len() {
                    i += 1;
                    workspace_opt = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--workspace=") => {
                workspace_opt = Some(PathBuf::from(&arg["--workspace=".len()..]));
            }
            "--kernel-version" => {
                if i + 1 < args.len() {
                    i += 1;
                    kernel_version = args[i].clone();
                }
            }
            arg if arg.starts_with("--kernel-version=") => {
                kernel_version = arg["--kernel-version=".len()..].to_string();
            }
            arg if !arg.starts_with('-') && archive_path_opt.is_none() => {
                archive_path_opt = Some(PathBuf::from(arg));
            }
            other => {
                eprintln!("Unknown argument: {other}");
                return ExitCode::from(1);
            }
        }
        i += 1;
    }

    let Some(archive_path) = archive_path_opt else {
        eprintln!("Error: archive path is required.");
        eprintln!("Usage: dlabs-server package inspect <archive_path>");
        return ExitCode::from(1);
    };

    let workspace_root = workspace_opt
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    match PackageInstaller::inspect(&archive_path, &workspace_root, &kernel_version) {
        Ok((archive, diff)) => {
            println!("Package Archive: {}", archive_path.display());
            println!("  Slug:          {}", archive.slug);
            println!("  Name:          {}", archive.name);
            println!("  Version:       {}", archive.version);
            println!(
                "  Type:          {}",
                if archive.is_widget {
                    "Widget"
                } else {
                    "Plugin"
                }
            );
            println!(
                "  Backend:       {}",
                archive.backend.as_deref().unwrap_or("none")
            );
            println!("  Artifact Hash: {}", archive.artifact_hash);
            println!("  Manifest Hash: {}", archive.manifest_hash);
            if let Some(min) = archive.min_kernel {
                println!("  Min Kernel:    {min}");
            }
            if let Some(max) = archive.max_kernel {
                println!("  Max Kernel:    {max}");
            }
            println!("Permissions ({}):", diff.all_permissions.len());
            for item in &diff.all_permissions {
                println!(
                    "  - [{}] {} (danger: {})",
                    item.category, item.title, item.danger
                );
                if !item.detail.is_empty() {
                    println!("    {}", item.detail);
                }
            }
            if diff.has_new_permissions {
                println!();
                println!("New / Elevated Permissions Required:");
                print_permission_diff(&diff);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("Inspection failed: {e}");
            ExitCode::from(1)
        }
    }
}
