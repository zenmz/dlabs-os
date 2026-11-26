//! Daemon (supervisor) health and host metrics for the desktop UI, MCP agents and the CLI (upstream `DaemonHealthService`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use dlabs_config::Config;
use dlabs_supervisor::SupervisorHandle;
use serde_json::{Value, json};

/// The token-authenticated supervisor API (upstream `App\Support\Runner`).
#[derive(Debug, Clone)]
pub struct RunnerClient {
    base: String,
    token: Option<String>,
    http: reqwest::Client,
}

impl RunnerClient {
    pub fn new(base: impl Into<String>, token: Option<String>) -> Self {
        let base = base.into().trim_end_matches('/').to_string();
        Self { base, token: token.filter(|t| !t.trim().is_empty()), http: reqwest::Client::new() }
    }

    /// The supervisor this process started.
    pub fn from_handle(handle: &SupervisorHandle) -> Self {
        Self::new(format!("http://{}", handle.addr()), Some(handle.token().to_string()))
    }

    /// The supervisor of the node configured by `config`, as `start_supervisor_service` writes its token.
    pub fn from_config(config: &Config) -> Self {
        let token = std::fs::read_to_string(Self::token_path(config)).ok().map(|t| t.trim().to_string());
        Self::new(format!("http://127.0.0.1:{}", config.ports.runner), token)
    }

    pub fn token_path(config: &Config) -> PathBuf {
        config.data_dir.join("daemons").join("drunner").join("token")
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// Whether a supervisor was ever set up here (its token exists); distinct from it answering.
    pub fn installed(&self) -> bool {
        self.token.is_some()
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.authed(self.http.get(format!("{}{path}", self.base)))
    }

    fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        req.header("X-Drunner-Token", self.token.as_deref().unwrap_or("")).timeout(Duration::from_secs(5))
    }

    fn unreachable(&self, e: &reqwest::Error) -> String {
        format!("drunnerd is not answering at {}: {e}", self.base)
    }

    pub async fn healthz(&self) -> bool {
        match self.http.get(format!("{}/healthz", self.base)).timeout(Duration::from_secs(2)).send().await {
            Ok(res) => res.status().is_success(),
            Err(_) => false,
        }
    }

    /// Re-reads manifests so newly installed packages are known.
    ///
    /// # Errors
    /// The runner does not answer or rejects the call.
    pub async fn reload(&self) -> Result<Vec<Value>, String> {
        let res = self.authed(self.http.post(format!("{}/reload", self.base))).send().await.map_err(|e| self.unreachable(&e))?;
        if !res.status().is_success() {
            return Err(format!("drunnerd answered {} for /reload", res.status().as_u16()));
        }
        Ok(res.json::<Value>().await.ok().and_then(|v| v["unit"].as_array().cloned()).unwrap_or_default())
    }

    /// # Errors
    /// The runner does not answer or rejects the call.
    pub async fn units(&self) -> Result<Vec<Value>, String> {
        let res = self.get("/units").send().await.map_err(|e| self.unreachable(&e))?;
        if !res.status().is_success() {
            return Err(format!("drunnerd answered {} for /units", res.status().as_u16()));
        }
        Ok(res.json::<Value>().await.ok().and_then(|v| v["unit"].as_array().cloned()).unwrap_or_default())
    }

    /// `None` for an unknown unit.
    ///
    /// # Errors
    /// The runner does not answer or fails with anything but 404.
    pub async fn unit(&self, slug: &str) -> Result<Option<Value>, String> {
        let res = self.get(&format!("/units/{}", encode(slug))).send().await.map_err(|e| self.unreachable(&e))?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !res.status().is_success() {
            return Err(format!("drunnerd answered {} for /units/{slug}", res.status().as_u16()));
        }
        res.json::<Value>().await.map(Some).map_err(|e| e.to_string())
    }

    /// Sends `start`, `stop`, `restart` or `run`; returns the unit summary after it.
    ///
    /// # Errors
    /// The command is rejected or the runner does not answer.
    pub async fn action(&self, slug: &str, action: &str) -> Result<Value, String> {
        let url = format!("{}/units/{}/{}", self.base, encode(slug), encode(action));
        let res = self.authed(self.http.post(url)).timeout(Duration::from_secs(10)).send().await.map_err(|e| self.unreachable(&e))?;
        if !res.status().is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(format!("drunnerd failed to run action {action} on unit {slug}: {body}"));
        }
        res.json::<Value>().await.map_err(|e| e.to_string())
    }

    /// # Errors
    /// The unit is unknown or the runner does not answer.
    pub async fn logs(&self, slug: &str, tail: usize) -> Result<Vec<Value>, String> {
        let res = self.get(&format!("/units/{}/logs?tail={tail}", encode(slug))).send().await.map_err(|e| self.unreachable(&e))?;
        if !res.status().is_success() {
            return Err(format!("drunnerd answered {} for logs {slug}", res.status().as_u16()));
        }
        Ok(res.json::<Value>().await.ok().and_then(|v| v["baris"].as_array().cloned()).unwrap_or_default())
    }

    /// # Errors
    /// The unit is unknown or the runner does not answer.
    pub async fn history(&self, slug: &str, limit: usize) -> Result<Vec<Value>, String> {
        let res = self.get(&format!("/units/{}/riwayat?n={limit}", encode(slug))).send().await.map_err(|e| self.unreachable(&e))?;
        if !res.status().is_success() {
            return Err(format!("drunnerd answered {} for history {slug}", res.status().as_u16()));
        }
        Ok(res.json::<Value>().await.ok().and_then(|v| v["riwayat"].as_array().cloned()).unwrap_or_default())
    }
}

fn encode(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub const DAEMON_ACTIONS: [&str; 4] = ["start", "stop", "restart", "run"];

/// Daemon status and host metrics; `runner: None` when this node runs without the supervisor (`--no-sidecars`).
#[derive(Debug, Clone)]
pub struct DaemonHealthService {
    runner: Option<RunnerClient>,
    disk_root: PathBuf,
}

impl DaemonHealthService {
    pub fn new(runner: Option<RunnerClient>, disk_root: impl Into<PathBuf>) -> Self {
        Self { runner, disk_root: disk_root.into() }
    }

    pub fn runner(&self) -> Option<&RunnerClient> {
        self.runner.as_ref()
    }

    fn require_runner(&self) -> Result<&RunnerClient, String> {
        self.runner.as_ref().ok_or_else(|| DISABLED_MESSAGE.to_string())
    }

    /// Operational status of every daemon plus the host metrics summary.
    pub async fn get_daemons_status(&self) -> Value {
        let system = self.get_system_metrics();
        let empty_summary = json!({ "total": 0, "running": 0, "failed": 0, "stopped": 0 });
        let Some(runner) = &self.runner else {
            return json!({
                "runner_installed": false,
                "runner_online": false,
                "runner_url": null,
                "summary": empty_summary,
                "daemons": [],
                "system": system,
                "message": DISABLED_MESSAGE,
            });
        };

        if !runner.healthz().await {
            let message = if runner.installed() {
                format!("drunnerd is installed but not responding at {}", runner.base())
            } else {
                "drunnerd is not set up on this node (start dlabs-server without --no-sidecars)".to_string()
            };
            return json!({
                "runner_installed": runner.installed(),
                "runner_online": false,
                "runner_url": runner.base(),
                "summary": empty_summary,
                "daemons": [],
                "system": system,
                "message": message,
            });
        }

        let units = match runner.units().await {
            Ok(units) => units,
            Err(e) => {
                return json!({
                    "runner_installed": runner.installed(),
                    "runner_online": false,
                    "runner_url": runner.base(),
                    "summary": empty_summary,
                    "daemons": [],
                    "system": system,
                    "message": format!("Failed to read the unit list from drunnerd: {e}"),
                });
            }
        };

        let daemons: Vec<Value> = units.iter().map(format_unit).collect();
        let count = |key: &str| daemons.iter().filter(|d| d[key].as_bool().unwrap_or(false)).count();
        let (running, failed) = (count("is_running"), count("is_failed"));
        json!({
            "runner_installed": runner.installed(),
            "runner_online": true,
            "runner_url": runner.base(),
            "summary": {
                "total": daemons.len(),
                "running": running,
                "failed": failed,
                "stopped": daemons.len() - running - failed,
            },
            "daemons": daemons,
            "system": system,
        })
    }

    /// One unit plus its run history; `Ok(None)` for an unknown unit.
    ///
    /// # Errors
    /// No supervisor, or it does not answer.
    pub async fn get_daemon_detail(&self, slug: &str) -> Result<Option<Value>, String> {
        let runner = self.require_runner()?;
        let Some(mut unit) = runner.unit(slug).await? else { return Ok(None) };
        let history = runner.history(slug, 15).await.unwrap_or_default();
        if let Some(obj) = unit.as_object_mut() {
            let uptime = obj.get("uptime_detik").and_then(Value::as_i64).unwrap_or(0);
            obj.insert("uptime_formatted".into(), json!(format_uptime(uptime)));
            obj.insert("riwayat".into(), Value::Array(history));
        }
        Ok(Some(unit))
    }

    /// # Errors
    /// No supervisor, an unknown unit, or it does not answer.
    pub async fn get_daemon_logs(&self, slug: &str, tail: usize) -> Result<Vec<Value>, String> {
        self.require_runner()?.logs(slug, tail).await
    }

    /// Sends a control action; audit logging is the caller's (it owns the activity log).
    ///
    /// # Errors
    /// An unsupported action, no supervisor, or the supervisor rejects it.
    pub async fn execute_action(&self, slug: &str, action: &str) -> Result<Value, String> {
        if !DAEMON_ACTIONS.contains(&action) {
            return Err(format!("Unsupported action: {action}. Options: {}", DAEMON_ACTIONS.join(", ")));
        }
        self.require_runner()?.action(slug, action).await
    }

    /// Host resource capacity: disk of the workspace volume, this process's memory, load average.
    pub fn get_system_metrics(&self) -> Value {
        system_metrics(&self.disk_root)
    }
}

const DISABLED_MESSAGE: &str = "The package daemon supervisor is not running on this node (started with --no-sidecars)";

fn format_unit(unit: &Value) -> Value {
    let status = unit["status"].as_str().unwrap_or("unknown").to_string();
    let lower = status.to_lowercase();
    let is_running = matches!(lower.as_str(), "running" | "jalan" | "up");
    let is_failed = matches!(lower.as_str(), "failed" | "dead" | "mati" | "backoff");
    let uptime = unit["uptime_detik"].as_i64().unwrap_or(0);
    json!({
        "slug": unit["slug"].as_str().unwrap_or("unknown"),
        "status": status,
        "is_running": is_running,
        "is_failed": is_failed,
        "pid": unit.get("pid").cloned().unwrap_or(Value::Null),
        "uptime_seconds": uptime,
        "uptime_formatted": format_uptime(uptime),
        "restart_count": unit["restart"].as_i64().unwrap_or(0),
        "health": unit["sehat"].as_str().unwrap_or("unknown"),
        "managed": unit["dikelola"].as_bool().unwrap_or(true),
        "kind": unit["tipe"].as_str().unwrap_or("service"),
        "program": unit.get("program").cloned().unwrap_or_else(|| json!([])),
        "schedule": unit.get("jadwal").cloned().unwrap_or(Value::Null),
        "last_run": unit.get("run_terakhir").cloned().unwrap_or(Value::Null),
    })
}

/// Upstream's compact Indonesian units: `d` seconds, `m` minutes, `j` hours.
pub fn format_uptime(seconds: i64) -> String {
    if seconds < 60 {
        return format!("{seconds}d");
    }
    if seconds < 3600 {
        return format!("{}m {}d", seconds / 60, seconds % 60);
    }
    format!("{}j {}m", seconds / 3600, (seconds % 3600) / 60)
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn mb(bytes: u64) -> String {
    format!("{} MB", round2(bytes as f64 / (1024.0 * 1024.0)))
}

fn gb(bytes: u64) -> String {
    format!("{} GB", round2(bytes as f64 / (1024.0 * 1024.0 * 1024.0)))
}

/// `(total, free)` of the volume holding `root`: the disk with the longest mount point that is a prefix of it.
fn disk_space(root: &Path) -> (u64, u64) {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| root.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map_or((0, 0), |d| (d.total_space(), d.available_space()))
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn peak_rss() -> Option<u64> {
    // SAFETY: getrusage only writes into the zeroed struct we pass.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        (libc::getrusage(libc::RUSAGE_SELF, &mut usage) == 0).then_some(usage)?
    };
    let max = u64::try_from(usage.ru_maxrss).ok()?;
    // macOS reports bytes, Linux kilobytes.
    Some(if cfg!(target_os = "macos") { max } else { max * 1024 })
}

#[cfg(not(unix))]
fn peak_rss() -> Option<u64> {
    None
}

fn system_metrics(disk_root: &Path) -> Value {
    let (total_disk, free_disk) = disk_space(disk_root);
    let used_disk = total_disk.saturating_sub(free_disk);
    let disk_percent = if total_disk > 0 { (used_disk as f64 / total_disk as f64 * 1000.0).round() / 10.0 } else { 0.0 };

    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let pid = sysinfo::get_current_pid().ok();
    if let Some(pid) = pid {
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
    }
    let current = pid.and_then(|pid| sys.process(pid)).map_or(0, sysinfo::Process::memory);
    let peak = peak_rss().map(|p| p.max(current));
    let total_memory = sys.total_memory();

    let load = sysinfo::System::load_average();
    let load_average = cfg!(unix).then(|| json!([round2(load.one), round2(load.five), round2(load.fifteen)]));

    let os_family = match std::env::consts::OS {
        "macos" => "Darwin",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    let os_description = format!(
        "{} {} ({})",
        sysinfo::System::name().unwrap_or_else(|| os_family.to_string()),
        sysinfo::System::kernel_version().unwrap_or_default(),
        std::env::consts::ARCH
    );

    json!({
        "app_version": env!("CARGO_PKG_VERSION"),
        "os_family": os_family,
        "os_description": os_description,
        "server_time": chrono::Utc::now().to_rfc3339(),
        "memory": {
            "current_bytes": current,
            "current_formatted": mb(current),
            "peak_bytes": peak,
            "peak_formatted": peak.map(mb),
            "limit": gb(total_memory),
        },
        "disk": {
            "total_bytes": total_disk,
            "total_formatted": gb(total_disk),
            "free_bytes": free_disk,
            "free_formatted": gb(free_disk),
            "used_bytes": used_disk,
            "used_formatted": gb(used_disk),
            "used_percent": disk_percent,
        },
        "load_average": load_average,
    })
}
