//! Package management CLI for DLabsOS server binary (`dlabs-server package ...`).

#![allow(clippy::print_stdout)]

use dlabs_config::PackageRoots;
use dlabs_plugin_host::installer::{
    InstallOptions, PackageArchive, PackageError, PackageInstaller, PermissionDiff,
};
use std::path::PathBuf;
use std::process::ExitCode;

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

/// Package data root of the configured node (`DLABS_PROFILE` / `DLABS_DATA_DIR` aware), shared with the running host.
fn configured_packages_dir() -> Result<PathBuf, String> {
    dlabs_config::Config::load(None, None)
        .map(|config| config.packages_data_dir())
        .map_err(|e| format!("failed to load configuration: {e}"))
}

/// Bundle and install roots: `--workspace` alone, else the configured workspace (discovered like the server) and install root.
fn cli_roots(workspace_opt: Option<PathBuf>) -> (PathBuf, Option<PathBuf>) {
    if let Some(root) = workspace_opt {
        return (root, None);
    }
    match dlabs_config::Config::load(None, None) {
        Ok(mut config) => {
            config.adopt_package_workspace_root();
            (config.workspace_root, config.install_root)
        }
        Err(_) => (std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")), None),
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
    println!("  --force               Overwrite an installed package; also skips consent and check warnings");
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

/// Shows what an SDK package may do before it is installed.
fn review_sdk_permissions(archive: &PackageArchive, diff: &PermissionDiff, upgrading: bool) {
    let Some(range) = &archive.sdk else {
        println!(
            "\"{}\" predates the SDK (no \"sdk\" in manifest.json) and runs with full access.",
            archive.slug
        );
        return;
    };
    println!(
        "\"{}\" ({}) needs SDK {range} and asks for:",
        archive.name, archive.slug
    );
    let capabilities: Vec<_> = diff.all_permissions.iter().filter(|p| p.category == "sdk").collect();
    if capabilities.is_empty() {
        println!("  (no extra permissions)");
    }
    for item in capabilities {
        let new = if upgrading && diff.new_permissions.contains(item) { " [new]" } else { "" };
        println!("  - {}: {}{new}", item.detail, item.title);
    }
}

/// Asks on an interactive terminal; without one, consent must come from `--consent`.
fn confirm_install() -> bool {
    use std::io::{BufRead, IsTerminal, Write};
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("Install it? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    if std::io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    !matches!(answer.trim().to_ascii_lowercase().as_str(), "n" | "no")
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

    let (bundle_root, install_root) = cli_roots(workspace_opt);
    let roots = PackageRoots::new(&bundle_root, install_root.as_deref().unwrap_or(&bundle_root));

    let (archive, diff) =
        match PackageInstaller::inspect(&archive_path, roots, &kernel_version) {
            Ok(res) => res,
            Err(e) => {
                eprintln!("Error inspecting package archive: {e}");
                return ExitCode::from(1);
            }
        };

    let installed = PackageInstaller::find_installed_manifest(roots, &archive.slug).is_some();
    if installed && !force {
        eprintln!(
            "Package \"{}\" is already installed. Use --force to overwrite.",
            archive.slug
        );
        return ExitCode::from(1);
    }
    review_sdk_permissions(&archive, &diff, installed);

    if diff.has_new_permissions && !consent && !force {
        eprintln!(
            "Package '{}' requests new or elevated permissions:",
            archive.slug
        );
        print_permission_diff(&diff);
        if !confirm_install() {
            eprintln!();
            eprintln!(
                "Consent required to proceed. Re-run with --consent to grant permissions and install."
            );
            return ExitCode::from(1);
        }
        consent = true;
    }

    let packages_dir = match configured_packages_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::from(1);
        }
    };
    let opts = InstallOptions {
        force,
        consent_granted: consent,
        kernel_version: &kernel_version,
        packages_dir: &packages_dir,
    };

    match PackageInstaller::install(&archive_path, roots, opts).await {
        Ok(report) => {
            println!(
                "Successfully installed {} '{}' (v{}) into '{}'",
                report.package_type, report.slug, report.version, report.folder_name
            );
            if let Err(error) = crate::p2p_cli::reload_listener().await {
                eprintln!("Installed, but the running server could not reload: {error}");
            }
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

    let (bundle_root, install_root) = cli_roots(workspace_opt);
    let roots = PackageRoots::new(&bundle_root, install_root.as_deref().unwrap_or(&bundle_root));

    let packages_dir = match configured_packages_dir() {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("Error: {e}");
            return ExitCode::from(1);
        }
    };

    match PackageInstaller::uninstall(&slug, roots, &packages_dir, purge).await {
        Ok(report) => {
            println!(
                "Successfully uninstalled {} '{}' (data purged: {})",
                report.package_type, report.slug, report.data_purged
            );
            // A widget's saved grid entries die with it, like `WidgetLayout::remove` in `widget:uninstall`.
            if report.package_type == "widget"
                && let Ok(config) = dlabs_config::Config::load(None, None)
                && let Ok(pool) = dlabs_db::DbPool::connect(&config.core_db_path()).await
            {
                dlabs_http::preferences::remove_widget_layout_entries(&pool, &report.slug).await;
            }
            if let Err(error) = crate::p2p_cli::reload_listener().await {
                eprintln!("Uninstalled, but the running server could not reload: {error}");
            }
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

    let (bundle_root, install_root) = cli_roots(None);
    let hint = install_root.as_deref().unwrap_or(&bundle_root);
    if let Err(e) = PackageInstaller::build_frontend_if_missing(&package_dir, Some(hint)) {
        eprintln!("Frontend build failed: {e}");
        return ExitCode::from(1);
    }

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

    let (bundle_root, install_root) = cli_roots(workspace_opt);
    let roots = PackageRoots::new(&bundle_root, install_root.as_deref().unwrap_or(&bundle_root));

    match PackageInstaller::inspect(&archive_path, roots, &kernel_version) {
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
            println!("  SDK:           {}", archive.sdk.as_deref().unwrap_or("none (full access)"));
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
