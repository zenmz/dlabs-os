//! Operator subcommand dispatch (ports of the Laravel artisan commands).

use crate::{
    daemon_cli, env_cli, import_cli, key_cli, license_cli, p2p_cli, package_cli, provision_cli, runner_cli,
    update_cli,
};
use std::process::ExitCode;

/// Runs the operator subcommand named by `args[1]`; `None` means "start the server".
pub async fn dispatch(args: &[String]) -> Option<ExitCode> {
    let sub = args.get(1)?;
    let rest = &args[2..];
    let code = match sub.as_str() {
        "package" => package_cli::handle_package_command(rest).await,
        "env" => env_cli::handle_env_command(rest).await,
        "daemon" => daemon_cli::handle_daemon_command(rest).await,
        "runner" => runner_cli::handle_runner_command(rest).await,
        "license" => license_cli::handle_license_command(rest).await,
        "key" => key_cli::handle_key_command(rest).await,
        "key:issue" => key_cli::handle_issue(rest).await,
        "p2p" => p2p_cli::handle_p2p_command(rest).await,
        "update" => update_cli::handle_update_command(rest).await,
        "provision" => provision_cli::handle_provision_command(rest).await,
        "import" => import_cli::handle_import_command(rest).await,
        "--help" | "-h" | "help" => {
            print_top_help();
            ExitCode::SUCCESS
        }
        _ => return None,
    };
    Some(code)
}

#[allow(clippy::print_stdout)]
fn print_top_help() {
    println!("DLabsOS Server Binary & Operator CLI");
    println!();
    println!("Usage: dlabs-server [OPTIONS]");
    println!("       dlabs-server <subcommand> [OPTIONS]");
    println!();
    println!("Operator Subcommands:");
    println!("  package               Manage, install, pack, and inspect packages (.dlpkg)");
    println!("  env                   Environment and credential initialization (env:init)");
    println!("  daemon                Package daemon build and sync (daemon:sync/build)");
    println!("  runner                Background daemon operational health and installation");
    println!("  license               Core license gate readiness check and root policy seeding");
    println!("  key                   KeyVault envelope generation and management (key:issue)");
    println!("  p2p                   P2P listener reload and mailbox compaction");
    println!("  update                Check, apply, and rebuild repository updates");
    println!("  provision             Package prerequisite system provisioning");
    println!("  import                Import legacy DLabsOS install (env, DB split, P2P, keys, packages)");
    println!();
    println!("Server Options:");
    println!("  --profile <dev|production> Run with specific configuration profile");
    println!("  --config <path>            Explicit path to server configuration TOML");
    println!("  --bind <ip>                Address to bind server listener to (default: 127.0.0.1, or DLABS_HOST)");
    println!("  --print-config             Print resolved server configuration and exit");
    println!("  --help, -h                 Show this help message");
}
