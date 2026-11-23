#![allow(clippy::print_stdout)]

use std::path::PathBuf;
use std::process::ExitCode;

use dlabs_contract::case::load_cases_from_path;
use dlabs_contract::coverage::generate_coverage_report;
use dlabs_contract::runner::{Target, run_cases};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.is_empty() {
        print_help();
        return ExitCode::from(1);
    }

    if args.contains(&"--help".to_string()) || args.contains(&"-h".to_string()) {
        print_help();
        return ExitCode::SUCCESS;
    }

    if args[0] == "coverage" {
        return match run_coverage_cli(&args[1..]) {
            Ok(code) => code,
            Err(e) => {
                eprintln!("Error generating coverage report: {e}");
                ExitCode::from(1)
            }
        };
    }

    match run_test_cli(&args).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("Error executing contract test suite: {e}");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!("DLabsOS Contract Test Runner");
    println!();
    println!("Usage:");
    println!("  dlabs-contract [--target <laravel|rust|both>] [--port <PORT>] <PATHS...>");
    println!("  dlabs-contract coverage --module <MODULE_NAME> [--cases <PATH>]");
    println!();
    println!("Options:");
    println!("  --target <TARGET>   Execution target: laravel | rust | both (default: laravel)");
    println!("  --port <PORT>       Port for test server instance (default: ephemeral)");
    println!("  --module <NAME>     Module to generate route coverage report for");
    println!("  --cases <PATH>      Directory containing YAML contract cases");
    println!("  --help, -h          Show this help message");
}

fn run_coverage_cli(args: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut module: Option<String> = None;
    let mut cases_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--module" | "-m" => {
                if i + 1 < args.len() {
                    module = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--cases" | "-c" => {
                if i + 1 < args.len() {
                    cases_dir = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let Some(mod_name) = module else {
        eprintln!("Error: --module <MODULE_NAME> is required for coverage report.");
        return Ok(ExitCode::from(1));
    };

    let workspace_root = find_workspace_root()?;
    let report = generate_coverage_report(&workspace_root, &mod_name, cases_dir.as_deref())?;
    report.print_summary();

    Ok(ExitCode::SUCCESS)
}

async fn run_test_cli(args: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let mut target = Target::Laravel;
    let mut port: Option<u16> = None;
    let mut paths = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--target" | "-t" => {
                if i + 1 < args.len() {
                    target = Target::from_str_name(&args[i + 1]).ok_or_else(|| {
                        format!(
                            "Invalid target: {}. Must be laravel, rust, or both",
                            args[i + 1]
                        )
                    })?;
                    i += 1;
                }
            }
            "--port" | "-p" => {
                if i + 1 < args.len() {
                    port = Some(args[i + 1].parse::<u16>()?);
                    i += 1;
                }
            }
            arg if !arg.starts_with('-') => {
                paths.push(PathBuf::from(arg));
            }
            other => {
                return Err(format!("Unknown option: {other}").into());
            }
        }
        i += 1;
    }

    if paths.is_empty() {
        paths.push(PathBuf::from("tests/contract"));
    }

    let workspace_root = find_workspace_root()?;
    let mut all_cases = Vec::new();

    for p in paths {
        let abs_path = if p.is_relative() {
            workspace_root.join(p)
        } else {
            p
        };

        if abs_path.exists() {
            let loaded = load_cases_from_path(&abs_path)?;
            all_cases.extend(loaded);
        } else {
            eprintln!("Warning: path '{}' does not exist", abs_path.display());
        }
    }

    if all_cases.is_empty() {
        eprintln!("No contract test cases found.");
        return Ok(ExitCode::from(1));
    }

    println!("Loaded {} contract test case(s).", all_cases.len());
    let report = run_cases(&workspace_root, &all_cases, target, port).await?;
    report.print_summary();

    if report.failed > 0 {
        Ok(ExitCode::from(1))
    } else {
        Ok(ExitCode::SUCCESS)
    }
}

fn find_workspace_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut cur = std::env::current_dir()?;
    for _ in 0..6 {
        if cur.join("Cargo.toml").is_file() && cur.join("artisan").is_file() {
            return Ok(cur);
        }
        if !cur.pop() {
            break;
        }
    }
    std::env::current_dir().map_err(Into::into)
}
