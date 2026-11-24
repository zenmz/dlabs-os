#![allow(clippy::print_stdout)]

//! Standalone aichatd daemon binary.

use dlabs_agent::{start_agent_server, AgentManager, AgentServerConfig};
use std::net::SocketAddr;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let args: Vec<String> = std::env::args().collect();
    let mut host = "127.0.0.1".to_string();
    let mut port = 3037u16;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--host" => {
                if i + 1 < args.len() {
                    host = args[i + 1].clone();
                    i += 1;
                }
            }
            "--port" => {
                if i + 1 < args.len() {
                    if let Ok(p) = args[i + 1].parse::<u16>() {
                        port = p;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    println!("Starting aichatd on {addr}...");

    let driver = Arc::new(dlabs_agent::ClaudeCliDriver::new());
    let fallback = Arc::new(dlabs_agent::AnthropicApiDriver::new(
        std::env::var("ANTHROPIC_API_KEY").ok(),
    ));

    let manager = Arc::new(
        AgentManager::new(driver).with_fallback(fallback),
    );

    let config = AgentServerConfig {
        addr,
        allow_origin: "*".to_string(),
    };

    let handle = start_agent_server(config, manager).await?;
    println!("aichatd running at http://{}", handle.addr);

    tokio::signal::ctrl_c().await?;
    println!("Shutting down aichatd...");
    handle.shutdown();

    Ok(())
}
