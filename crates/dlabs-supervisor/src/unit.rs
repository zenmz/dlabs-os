//! Unit model, token substitution, and manifest parsing for DLabs supervisor.

use crate::backoff::BackoffPolicy;
use crate::crashloop::CrashLoopPolicy;
use crate::health::HealthCheck;
use crate::log::LogConfig;
use crate::memory::DEFAULT_MEMORY_INTERVAL;
use dlabs_jobs::scheduler::schedule::Schedule;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Origin where the unit declaration was discovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Core,
    Plugin,
    Widget,
    Repo,
    Runtime,
}

impl Origin {
    pub fn as_str(&self) -> &'static str {
        match self {
            Origin::Core => "core",
            Origin::Plugin => "plugin",
            Origin::Widget => "widget",
            Origin::Repo => "repo",
            Origin::Runtime => "runtime",
        }
    }
}

/// Unit execution kind: continuous service or scheduled oneshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitKind {
    Service,
    Oneshot,
}

/// Process restart policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestartPolicy {
    Always,
    OnFailure,
    Never,
}

/// Health check configuration.
#[derive(Debug, Clone)]
pub struct HealthConfig {
    pub check: HealthCheck,
    pub interval: Duration,
    pub grace: Duration,
    pub failures_threshold: u32,
    pub on_failure_restart: bool,
}

/// Execution outcome of a oneshot unit run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    pub selesai_unix: i64,
    pub durasi_detik: i64,
    pub kode: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sebab: Option<String>,
}

/// Fully resolved unit ready to be supervised.
#[derive(Debug, Clone)]
pub struct Unit {
    pub slug: String,
    pub name: String,
    pub origin: Origin,
    pub manifest_path: PathBuf,
    pub runtime: String,
    pub build: Vec<String>,
    pub ready: Option<String>,
    pub program: Vec<String>,
    pub cwd: PathBuf,
    pub env: HashMap<String, String>,
    pub port: Option<u16>,
    pub socket: Option<String>,
    pub kind: UnitKind,
    pub enabled: bool,
    pub restart: RestartPolicy,
    pub backoff: BackoffPolicy,
    pub crashloop: CrashLoopPolicy,
    pub requires: Vec<String>,
    pub stop_signal: String,
    pub stop_timeout: Duration,
    pub health: Option<HealthConfig>,
    pub log: LogConfig,
    pub schedule: Option<Schedule>,
    /// Ceiling on the process's physical footprint in bytes; 0 = none. Outside `fingerprint()`: a new ceiling restarts nothing.
    pub memory_max: u64,
    pub memory_interval: Duration,
    pub broken: Option<String>,
}

impl Unit {
    /// Computes a normalized SHA-256 fingerprint of the unit configuration.
    pub fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.slug.as_bytes());
        for p in &self.program {
            hasher.update(p.as_bytes());
        }
        hasher.update(self.cwd.to_string_lossy().as_bytes());
        let mut sorted_env: Vec<_> = self.env.iter().collect();
        sorted_env.sort_by_key(|(k, _)| *k);
        for (k, v) in sorted_env {
            hasher.update(k.as_bytes());
            hasher.update(v.as_bytes());
        }
        for r in &self.requires {
            hasher.update(r.as_bytes());
        }
        hasher.update(self.stop_timeout.as_secs().to_le_bytes());
        hex::encode(hasher.finalize())
    }
}

/// Summary format representing unit state in HTTP API responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitSummary {
    pub slug: String,
    pub asal: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uptime_detik: Option<i64>,
    pub restart: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sebab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sehat: Option<String>,
    pub dikelola: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sehat_gagal: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memori_byte: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memori_maks: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rusak: Option<String>,
    pub program: Vec<String>,
    pub cwd: String,
    pub env: HashMap<String, String>,
    pub sidik: String,
    pub tipe: String,
    pub manifest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jadwal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub berikutnya_unix: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_terakhir: Option<RunResult>,
}

/// Token mapping used for path and variable substitution.
pub fn tokens(root: &Path, manifest_path: &Path, slug: &str, port: Option<u16>, socket: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert("{ROOT}".to_string(), root.to_string_lossy().into_owned());
    map.insert("{SOURCE}".to_string(), daemon_source(root, manifest_path, slug).to_string_lossy().into_owned());
    map.insert("{RUNTIME}".to_string(), root.join("storage").join("daemons").join(slug).to_string_lossy().into_owned());

    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_else(|_| ".".to_string());
    map.insert("{HOME}".to_string(), home);

    let uid = std::env::var("UID").unwrap_or_else(|_| "1000".to_string());
    map.insert("{UID}".to_string(), uid);

    #[cfg(target_os = "windows")]
    map.insert("{EXE}".to_string(), ".exe".to_string());
    #[cfg(not(target_os = "windows"))]
    map.insert("{EXE}".to_string(), "".to_string());

    map.insert("{CARGO_OUT}".to_string(), "target/release".to_string());

    if let Some(p) = port {
        map.insert("{PORT}".to_string(), p.to_string());
    }
    if let Some(s) = socket {
        map.insert("{SOCKET}".to_string(), s.to_string());
    }

    map
}

/// Single-pass non-recursive token substitution matching PHP strtr and Go drunner.
pub fn substitute(text: &str, tok: &HashMap<String, String>) -> String {
    let mut out = text.to_string();
    for (k, v) in tok {
        out = out.replace(k, v);
    }
    out
}

/// Determines the source directory for a daemon based on its manifest location.
pub fn daemon_source(root: &Path, manifest_path: &Path, slug: &str) -> PathBuf {
    let dir = manifest_path.parent().unwrap_or(root);
    let parent_of_dir = dir.parent().unwrap_or(root);

    if parent_of_dir == root.join("daemons") {
        dir.to_path_buf()
    } else if parent_of_dir == root.join("plugins") || parent_of_dir == root.join("widgets") {
        dir.join("daemon").join(slug)
    } else {
        root.join("daemons").join(slug)
    }
}

/// Parses units from a manifest JSON file.
pub fn from_manifest(root: &Path, manifest_path: &Path, origin: Origin, content: &[u8]) -> Vec<Unit> {
    let fallback = fallback_name(manifest_path, origin);
    let val: serde_json::Value = match serde_json::from_slice(content) {
        Ok(v) => v,
        Err(e) => {
            return vec![Unit {
                slug: fallback,
                name: String::new(),
                origin,
                manifest_path: manifest_path.to_path_buf(),
                runtime: String::new(),
                build: Vec::new(),
                ready: None,
                program: Vec::new(),
                cwd: root.to_path_buf(),
                env: HashMap::new(),
                port: None,
                socket: None,
                kind: UnitKind::Service,
                enabled: false,
                restart: RestartPolicy::Never,
                backoff: BackoffPolicy::default(),
                crashloop: CrashLoopPolicy::default(),
                requires: Vec::new(),
                stop_signal: "TERM".to_string(),
                stop_timeout: Duration::from_secs(10),
                health: None,
                log: LogConfig::default(),
                schedule: None,
                memory_max: 0,
                memory_interval: DEFAULT_MEMORY_INTERVAL,
                broken: Some(format!("manifest cannot be parsed: {e}")),
            }];
        }
    };

    let mut units = Vec::new();

    // 1. Single "daemon" block
    if let Some(daemon_val) = val.get("daemon").cloned() {
        if daemon_val.is_object() {
            let slug = val
                .get("slug")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&fallback);
            units.push(parse_block(root, manifest_path, origin, slug, &daemon_val));
        } else {
            units.push(broken_unit(manifest_path, origin, &fallback, "field 'daemon' is not an object"));
        }
    }

    // 2. "daemons" array
    if let Some(daemons_arr) = val.get("daemons").and_then(serde_json::Value::as_array) {
        for (i, entry) in daemons_arr.iter().enumerate() {
            if let Some(name) = entry.get("name").and_then(serde_json::Value::as_str) {
                units.push(parse_block(root, manifest_path, origin, name, entry));
            } else {
                let err_slug = format!("{fallback}#daemons[{i}]");
                units.push(broken_unit(manifest_path, origin, &err_slug, "entry of 'daemons' missing 'name' field"));
            }
        }
    }

    units
}

fn broken_unit(manifest_path: &Path, origin: Origin, slug: &str, reason: &str) -> Unit {
    Unit {
        slug: slug.to_string(),
        name: slug.to_string(),
        origin,
        manifest_path: manifest_path.to_path_buf(),
        runtime: String::new(),
        build: Vec::new(),
        ready: None,
        program: Vec::new(),
        cwd: PathBuf::from("."),
        env: HashMap::new(),
        port: None,
        socket: None,
        kind: UnitKind::Service,
        enabled: false,
        restart: RestartPolicy::Never,
        backoff: BackoffPolicy::default(),
        crashloop: CrashLoopPolicy::default(),
        requires: Vec::new(),
        stop_signal: "TERM".to_string(),
        stop_timeout: Duration::from_secs(10),
        health: None,
        log: LogConfig::default(),
        schedule: None,
        memory_max: 0,
        memory_interval: DEFAULT_MEMORY_INTERVAL,
        broken: Some(reason.to_string()),
    }
}

fn fallback_name(manifest_path: &Path, origin: Origin) -> String {
    if origin == Origin::Repo || origin == Origin::Runtime {
        manifest_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unit")
            .to_string()
    } else {
        manifest_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("unit")
            .to_string()
    }
}

fn parse_block(root: &Path, manifest_path: &Path, origin: Origin, slug: &str, block: &serde_json::Value) -> Unit {
    #[allow(unused_mut)]
    let mut b = block.clone();
    #[cfg(target_os = "windows")]
    if let Some(win) = block.get("windows").and_then(serde_json::Value::as_object) {
        if let Some(obj) = b.as_object_mut() {
            for (k, v) in win {
                obj.insert(k.clone(), v.clone());
            }
        }
    }

    let port = b.get("port").and_then(serde_json::Value::as_u64).map(|p| p as u16);
    let socket = b.get("socket").and_then(serde_json::Value::as_str);

    let tok = tokens(root, manifest_path, slug, port, socket);

    let name = b.get("name").and_then(serde_json::Value::as_str).unwrap_or(slug).to_string();
    let runtime = b.get("runtime").and_then(serde_json::Value::as_str).unwrap_or("").to_string();

    let build: Vec<String> = b
        .get("build")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(|s| substitute(s, &tok))
                .collect()
        })
        .unwrap_or_default();

    let ready = b
        .get("ready")
        .and_then(serde_json::Value::as_str)
        .map(|s| substitute(s, &tok));

    let program: Vec<String> = b
        .get("program")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(|s| substitute(s, &tok))
                .collect()
        })
        .unwrap_or_default();

    let cwd = if let Some(c) = b.get("cwd").and_then(serde_json::Value::as_str) {
        PathBuf::from(substitute(c, &tok))
    } else if origin == Origin::Repo || origin == Origin::Runtime {
        root.to_path_buf()
    } else {
        daemon_source(root, manifest_path, slug)
    };

    let mut env = HashMap::new();
    if let Some(obj) = b.get("env").and_then(serde_json::Value::as_object) {
        for (k, v) in obj {
            if let Some(val_str) = v.as_str() {
                env.insert(k.clone(), substitute(val_str, &tok));
            }
        }
    }

    let kind_str = b.get("type").and_then(serde_json::Value::as_str).unwrap_or("service");
    let kind = if kind_str == "oneshot" {
        UnitKind::Oneshot
    } else {
        UnitKind::Service
    };

    let enabled = b.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(true);

    let restart_str = b.get("restart").and_then(serde_json::Value::as_str).unwrap_or("on-failure");
    let restart = match restart_str {
        "always" => RestartPolicy::Always,
        "never" => RestartPolicy::Never,
        _ => RestartPolicy::OnFailure,
    };

    let backoff = if let Some(bk) = b.get("backoff").and_then(serde_json::Value::as_object) {
        let min_s = bk.get("min").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(1));
        let max_s = bk.get("max").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(60));
        let factor = bk.get("factor").and_then(serde_json::Value::as_f64).unwrap_or(2.0);
        BackoffPolicy::new(min_s, max_s, factor)
    } else {
        BackoffPolicy::default()
    };

    let crashloop = if let Some(cl) = b.get("crashloop").and_then(serde_json::Value::as_object) {
        let restarts = cl.get("restarts").and_then(serde_json::Value::as_u64).unwrap_or(5) as usize;
        let window = cl.get("window").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(60));
        CrashLoopPolicy::new(restarts, window)
    } else {
        CrashLoopPolicy::default()
    };

    let requires: Vec<String> = b
        .get("requires")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();

    let stop_signal = b.get("stop_signal").and_then(serde_json::Value::as_str).unwrap_or("TERM").to_string();
    let stop_timeout = b
        .get("stop_timeout")
        .and_then(serde_json::Value::as_str)
        .and_then(parse_duration)
        .unwrap_or(Duration::from_secs(10));

    let health = parse_health(&b, &tok);

    let log = if let Some(l) = b.get("log").and_then(serde_json::Value::as_object) {
        let max_size_bytes = l.get("max_size").and_then(serde_json::Value::as_str).and_then(parse_byte_size).unwrap_or(10 * 1024 * 1024);
        let max_files = l.get("keep").and_then(serde_json::Value::as_u64).unwrap_or(3) as usize;
        LogConfig { max_size_bytes, max_files }
    } else {
        LogConfig::default()
    };

    let mut broken = None;
    let memory_max = match b.get("memory_max").map(parse_memory_max) {
        None => 0,
        Some(Ok(n)) => n,
        Some(Err(e)) => {
            broken = Some(format!("memory_max: {e}"));
            0
        }
    };
    let memory_interval = match b.get("memory_interval") {
        None => DEFAULT_MEMORY_INTERVAL,
        Some(v) => match v.as_str().and_then(parse_duration) {
            Some(d) if d.is_zero() => DEFAULT_MEMORY_INTERVAL,
            Some(d) => d,
            None => {
                broken.get_or_insert_with(|| format!("memory_interval: invalid duration {v}"));
                DEFAULT_MEMORY_INTERVAL
            }
        },
    };

    let schedule = parse_schedule(&b);

    Unit {
        slug: slug.to_string(),
        name,
        origin,
        manifest_path: manifest_path.to_path_buf(),
        runtime,
        build,
        ready,
        program,
        cwd,
        env,
        port,
        socket: socket.map(|s| substitute(s, &tok)),
        kind,
        enabled,
        restart,
        backoff,
        crashloop,
        requires,
        stop_signal,
        stop_timeout,
        health,
        log,
        memory_max,
        memory_interval,
        schedule,
        broken,
    }
}

/// A ceiling that cannot be read makes the unit broken: a typo silently meaning "no ceiling" would leave the leak unguarded.
fn parse_memory_max(v: &serde_json::Value) -> Result<u64, String> {
    let n = match v {
        serde_json::Value::String(s) => parse_byte_size(s).ok_or_else(|| format!("invalid size {s:?}"))?,
        serde_json::Value::Number(n) => n.as_u64().ok_or_else(|| format!("invalid size {n}"))?,
        other => return Err(format!("invalid size {other}")),
    };
    if n == 0 {
        return Err("must be greater than zero".to_string());
    }
    Ok(n)
}

fn parse_health(b: &serde_json::Value, tok: &HashMap<String, String>) -> Option<HealthConfig> {
    if let Some(h) = b.get("health") {
        if let Some(url_str) = h.as_str() {
            let substituted = substitute(url_str, tok);
            return Some(HealthConfig {
                check: HealthCheck::http(substituted, Duration::from_secs(5)),
                interval: Duration::from_secs(15),
                grace: Duration::from_secs(20),
                failures_threshold: 3,
                on_failure_restart: true,
            });
        }
        if let Some(obj) = h.as_object() {
            let h_type = obj.get("type").and_then(serde_json::Value::as_str).unwrap_or("http");
            let timeout = obj.get("timeout").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(5));
            let interval = obj.get("interval").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(15));
            let grace = obj.get("grace").and_then(serde_json::Value::as_str).and_then(parse_duration).unwrap_or(Duration::from_secs(20));
            let failures = obj.get("failures").and_then(serde_json::Value::as_u64).unwrap_or(3) as u32;
            let on_fail = obj.get("on_fail").and_then(serde_json::Value::as_str).unwrap_or("restart");
            let on_failure_restart = on_fail == "restart";

            let check = match h_type {
                "tcp" => {
                    let addr = obj.get("addr").and_then(serde_json::Value::as_str).unwrap_or("127.0.0.1:80");
                    HealthCheck::tcp(substitute(addr, tok), timeout)
                }
                _ => {
                    let url = obj.get("url").and_then(serde_json::Value::as_str).unwrap_or("http://127.0.0.1:80/healthz");
                    HealthCheck::http(substitute(url, tok), timeout)
                }
            };

            return Some(HealthConfig {
                check,
                interval,
                grace,
                failures_threshold: failures,
                on_failure_restart,
            });
        }
    }
    None
}

fn parse_schedule(b: &serde_json::Value) -> Option<Schedule> {
    let s = b.get("schedule")?.as_object()?;
    let mut map = HashMap::new();
    for (k, v) in s {
        map.insert(k.clone(), v.clone());
    }
    Schedule::parse_map(&map).ok()
}

/// Parses simple duration strings like "5s", "10m", "1h", "60s".
pub fn parse_duration(s: &str) -> Option<Duration> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_suffix("ms") {
        rest.parse::<u64>().ok().map(Duration::from_millis)
    } else if let Some(rest) = trimmed.strip_suffix('s') {
        rest.parse::<u64>().ok().map(Duration::from_secs)
    } else if let Some(rest) = trimmed.strip_suffix('m') {
        rest.parse::<u64>().ok().map(|m| Duration::from_secs(m * 60))
    } else if let Some(rest) = trimmed.strip_suffix('h') {
        rest.parse::<u64>().ok().map(|h| Duration::from_secs(h * 3600))
    } else {
        trimmed.parse::<u64>().ok().map(Duration::from_secs)
    }
}

/// Parses human-readable byte sizes like "10MB", "500KB", "1GB".
pub fn parse_byte_size(s: &str) -> Option<u64> {
    let trimmed = s.trim().to_uppercase();
    if let Some(rest) = trimmed.strip_suffix("GB") {
        rest.trim().parse::<u64>().ok().map(|g| g * 1024 * 1024 * 1024)
    } else if let Some(rest) = trimmed.strip_suffix("MB") {
        rest.trim().parse::<u64>().ok().map(|m| m * 1024 * 1024)
    } else if let Some(rest) = trimmed.strip_suffix("KB") {
        rest.trim().parse::<u64>().ok().map(|k| k * 1024)
    } else if let Some(rest) = trimmed.strip_suffix('B') {
        rest.trim().parse::<u64>().ok()
    } else {
        trimmed.parse::<u64>().ok()
    }
}
