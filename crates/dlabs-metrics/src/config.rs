//! Configuration and CLI argument parser for metricsd.

use crate::types::parse_duration;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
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
    /// SQLite database path.
    pub db_path: PathBuf,
    /// DB write cadence; each row is that window's average and peak.
    pub persist_interval: Duration,
    /// Retention of samples and finished events.
    pub retention: Duration,
    /// Top-process refresh cadence while a detail subscriber is connected.
    pub proc_interval: Duration,
    /// Event thresholds in percent.
    pub alert_cpu: f64,
    pub alert_ram: f64,
    pub alert_swap: f64,
    pub alert_disk: f64,
    /// How long a metric must stay at or above its threshold to open an event.
    pub alert_sustain: Duration,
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
            persist_interval: Duration::from_secs(5),
            retention: Duration::from_secs(168 * 3600),
            proc_interval: Duration::from_secs(3),
            alert_cpu: 90.0,
            alert_ram: 90.0,
            alert_swap: 80.0,
            alert_disk: 90.0,
            alert_sustain: Duration::from_secs(60),
            allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758"
                .to_string(),
        }
    }
}

fn set<T: FromStr>(slot: &mut T, flag: &str, val: &str) {
    match val.parse() {
        Ok(v) => *slot = v,
        Err(_) => warn!(flag, value = val, "invalid flag value, keeping default"),
    }
}

fn set_duration(slot: &mut Duration, flag: &str, val: &str) {
    match parse_duration(val) {
        Ok(d) => *slot = d,
        Err(_) => warn!(flag, value = val, "invalid duration flag, keeping default"),
    }
}

impl MetricsConfig {
    /// Parses process arguments with the Go daemon flags (`-addr 127.0.0.1:3030`, `-interval=1s`, ...).
    pub fn parse_cli() -> Self {
        Self::parse_args(std::env::args().skip(1))
    }

    /// Parses flags in `-name value` or `-name=value` form; unknown flags are ignored with a warning.
    pub fn parse_args(args: impl IntoIterator<Item = String>) -> Self {
        let mut cfg = Self::default();
        let mut it = args.into_iter();

        while let Some(arg) = it.next() {
            let flag = arg.trim_start_matches('-');
            let (name, inline) = match flag.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (flag, None),
            };
            let Some(val) = inline.or_else(|| it.next()) else {
                warn!(flag = name, "flag without value, ignored");
                break;
            };
            match name {
                "addr" => set(&mut cfg.addr, name, &val),
                "interval" => set_duration(&mut cfg.interval, name, &val),
                "idle-interval" => set_duration(&mut cfg.idle_interval, name, &val),
                "history" => {
                    set(&mut cfg.history_size, name, &val);
                    cfg.history_size = cfg.history_size.max(1);
                }
                "mount" => cfg.mountpoint = PathBuf::from(val),
                "db" => cfg.db_path = PathBuf::from(val),
                "persist-interval" => set_duration(&mut cfg.persist_interval, name, &val),
                "retention" => set_duration(&mut cfg.retention, name, &val),
                "proc-interval" => set_duration(&mut cfg.proc_interval, name, &val),
                "alert-cpu" => set(&mut cfg.alert_cpu, name, &val),
                "alert-ram" => set(&mut cfg.alert_ram, name, &val),
                "alert-swap" => set(&mut cfg.alert_swap, name, &val),
                "alert-disk" => set(&mut cfg.alert_disk, name, &val),
                "alert-sustain" => set_duration(&mut cfg.alert_sustain, name, &val),
                "allow-origin" => cfg.allow_origin = val,
                other => warn!(flag = other, "unknown CLI argument, ignored"),
            }
        }

        cfg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_space_and_equals_forms() {
        let args = [
            "-addr",
            "127.0.0.1:3039",
            "-persist-interval=10s",
            "--alert-cpu",
            "75",
            "-proc-interval",
            "1500ms",
            "-history",
            "0",
        ]
        .map(String::from);
        let cfg = MetricsConfig::parse_args(args);
        assert_eq!(cfg.addr.port(), 3039);
        assert_eq!(cfg.persist_interval, Duration::from_secs(10));
        assert_eq!(cfg.alert_cpu, 75.0);
        assert_eq!(cfg.proc_interval, Duration::from_millis(1500));
        assert_eq!(cfg.history_size, 1);
        assert_eq!(cfg.alert_swap, 80.0);
    }
}
