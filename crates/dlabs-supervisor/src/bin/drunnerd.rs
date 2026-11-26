#![allow(clippy::print_stdout)]

//! Standalone drunnerd binary matching Go drunner.

use dlabs_supervisor::{
    load_or_create_runner_token, start_supervisor_server, SupervisorConfig,
};
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mut addr = SocketAddr::from(([127, 0, 0, 1], 3034));
    let mut root = PathBuf::from(".");
    let mut token_file = Some(PathBuf::from("storage/daemons/drunner/token"));
    let mut allow_origin = "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758".to_string();

    let mut args = std::env::args().skip(1);
    let mut command: Option<String> = None;
    let mut sub_arg: Option<String> = None;

    while let Some(arg) = args.next() {
        if let Some(flag) = arg.strip_prefix('-') {
            let flag = flag.trim_start_matches('-');
            match flag {
                "addr" => {
                    if let Some(a) = args.next().and_then(|val| val.parse().ok()) {
                        addr = a;
                    }
                }
                "root" => {
                    if let Some(val) = args.next() {
                        root = PathBuf::from(val);
                    }
                }
                "token-file" => {
                    if let Some(val) = args.next() {
                        token_file = Some(PathBuf::from(val));
                    }
                }
                "allow-origin" => {
                    if let Some(val) = args.next() {
                        allow_origin = val;
                    }
                }
                _ => {}
            }
        } else if command.is_none() {
            command = Some(arg);
        } else if sub_arg.is_none() {
            sub_arg = Some(arg);
        }
    }

    let token = load_or_create_runner_token(token_file.as_deref())?;

    match command.as_deref() {
        Some("status") => {
            let client = reqwest::Client::new();
            let res = client
                .get(format!("http://{addr}/units"))
                .header("X-Drunner-Token", &token)
                .send()
                .await?;
            let val: serde_json::Value = res.json().await?;
            let units = val.get("unit").and_then(|u| u.as_array());
            println!("{:<20} {:<10} {:<8} {:<10} {:<15}", "SLUG", "STATUS", "PID", "KIND", "HEALTH");
            println!("{:-<70}", "");
            if let Some(units) = units {
                for u in units {
                    let slug = u.get("slug").and_then(|v| v.as_str()).unwrap_or("-");
                    let status = u.get("status").and_then(|v| v.as_str()).unwrap_or("-");
                    let pid = u.get("pid").and_then(|v| v.as_i64()).map(|p| p.to_string()).unwrap_or_else(|| "-".to_string());
                    let kind = u.get("tipe").and_then(|v| v.as_str()).unwrap_or("-");
                    let health = u.get("sehat").and_then(|v| v.as_str()).unwrap_or("-");
                    println!("{:<20} {:<10} {:<8} {:<10} {:<15}", slug, status, pid, kind, health);
                }
            }
            return Ok(());
        }
        Some("start") => {
            if let Some(slug) = sub_arg {
                let client = reqwest::Client::new();
                let res = client
                    .post(format!("http://{addr}/units/{slug}/start"))
                    .header("X-Drunner-Token", &token)
                    .send()
                    .await?;
                println!("Started {slug}: {}", res.status());
            }
            return Ok(());
        }
        Some("stop") => {
            if let Some(slug) = sub_arg {
                let client = reqwest::Client::new();
                let res = client
                    .post(format!("http://{addr}/units/{slug}/stop"))
                    .header("X-Drunner-Token", &token)
                    .send()
                    .await?;
                println!("Stopped {slug}: {}", res.status());
            }
            return Ok(());
        }
        Some("restart") => {
            if let Some(slug) = sub_arg {
                let client = reqwest::Client::new();
                let res = client
                    .post(format!("http://{addr}/units/{slug}/restart"))
                    .header("X-Drunner-Token", &token)
                    .send()
                    .await?;
                println!("Restarted {slug}: {}", res.status());
            }
            return Ok(());
        }
        Some("reload") => {
            let client = reqwest::Client::new();
            let res = client
                .post(format!("http://{addr}/reload"))
                .header("X-Drunner-Token", &token)
                .send()
                .await?;
            println!("Reloaded manifests: {}", res.status());
            return Ok(());
        }
        _ => {}
    }

    let log_dir = root.join("storage").join("logs").join("drunner");
    let config = SupervisorConfig {
        addr,
        root,
        package_roots: Vec::new(),
        log_dir,
        token,
        allow_origin,
        in_process: Vec::new(),
    };

    info!(addr = %config.addr, "starting drunnerd");
    let handle = start_supervisor_server(config).await?;
    info!(addr = %handle.addr(), "drunnerd listening");

    tokio::signal::ctrl_c().await?;
    info!("shutting down drunnerd");
    handle.shutdown().await;

    Ok(())
}
