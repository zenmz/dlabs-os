//! Configuration and CLI argument parser for metricsd.

use crate::types::parse_duration;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tracing::warn;

/// Configuration options for the metrics daemon and embedded service.
#[derive(Debug, Clone)]
pub struct MetricsConfig {
    /// HTTP listen address (e.g. 127.0.0.1:3030).
    pub addr: SocketAddr,
    /// Fast sampling interval when live subscribers exist.
    pub interval: Duration,
    /// Slow sampling interval when no subscribers are connected (saves power).
    pub idle_interval: Duration,
    /// In-memory ring buffer capacity for live snapshots.
    pub history_size: usize,
    /// Monitored filesystem mountpoint.
    pub mountpoint: PathBuf,
    /// SQLite database path for persistent ring buffer.
    pub db_path: PathBuf,
    /// Cadence for persisting samples to SQLite.
    pub persist_interval: Duration,
    /// Maximum retention window for historical samples.
    pub retention: Duration,
    /// CORS allowed origins (comma-separated or "*").
    pub allow_origin: String,
}

impl Default for MetricsConfig {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        let default_mount = PathBuf::from("C:\\");
        #[cfg(not(target_os = "windows"))]
        let default_mount = PathBuf::from("/");

        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], 3030)),
            interval: Duration::from_secs(1),
            idle_interval: Duration::from_secs(60),
            history_size: 120,
            mountpoint: default_mount,
            db_path: PathBuf::from("storage/daemons/metrics/metrics.sqlite"),
            persist_interval: Duration::from_secs(15),
            retention: Duration::from_secs(168 * 3600),
            allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758"
                .to_string(),
        }
    }
}

impl MetricsConfig {
    /// Parses CLI flags matching the Go daemon flags (`-addr`, `-interval`, etc.).
    pub fn parse_cli() -> Self {
        let mut cfg = Self::default();
        let mut it = std::env::args().skip(1);

        while let Some(arg) = it.next() {
            let flag = arg.trim_start_matches('-');
            match flag {
                "addr" => {
                    if let Some(val) = it.next() {
                        if let Ok(addr) = val.parse() {
                            cfg.addr = addr;
                        } else {
                            warn!(addr = val, "invalid addr flag, keeping default");
                        }
                    }
                }
                "interval" => {
                    if let Some(val) = it.next() {
                        if let Ok(dur) = parse_duration(&val) {
                            cfg.interval = dur;
                        } else {
                            warn!(interval = val, "invalid interval flag, keeping default");
                        }
                    }
                }
                "idle-interval" => {
                    if let Some(val) = it.next() {
                        if let Ok(dur) = parse_duration(&val) {
                            cfg.idle_interval = dur;
                        } else {
                            warn!(idle_interval = val, "invalid idle-interval flag, keeping default");
                        }
                    }
                }
                "history" => {
                    if let Some(val) = it.next() {
                        if let Ok(n) = val.parse::<usize>() {
                            cfg.history_size = n.max(1);
                        } else {
                            warn!(history = val, "invalid history flag, keeping default");
                        }
                    }
                }
                "mount" => {
                    if let Some(val) = it.next() {
                        cfg.mountpoint = PathBuf::from(val);
                    }
                }
                "db" => {
                    if let Some(val) = it.next() {
                        cfg.db_path = PathBuf::from(val);
                    }
                }
                "persist-interval" => {
                    if let Some(val) = it.next() {
                        if let Ok(dur) = parse_duration(&val) {
                            cfg.persist_interval = dur;
                        } else {
                            warn!(persist_interval = val, "invalid persist-interval flag, keeping default");
                        }
                    }
                }
                "retention" => {
                    if let Some(val) = it.next() {
                        if let Ok(dur) = parse_duration(&val) {
                            cfg.retention = dur;
                        } else {
                            warn!(retention = val, "invalid retention flag, keeping default");
                        }
                    }
                }
                "allow-origin" => {
                    if let Some(val) = it.next() {
                        cfg.allow_origin = val;
                    }
                }
                other => {
                    warn!(flag = other, "unknown CLI argument, ignored");
                }
            }
        }

        cfg
    }
}
