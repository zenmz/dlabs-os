//! Host battery reader across macOS (`ioreg`), Linux (`/sys/class/power_supply`),
//! and Windows (`Win32_Battery` + ACPI `root/wmi` via PowerShell), with a short cache.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use tokio::process::Command;
use tokio::sync::Mutex;

const CACHE_TTL: Duration = Duration::from_secs(5);
const CMD_TIMEOUT: Duration = Duration::from_secs(5);
const UNKNOWN_MAC_MINUTES: i64 = 65535;
const UNKNOWN_WIN_RUN_TIME: i64 = 71_582_788;
const WIN_ON_AC: &[i64] = &[2, 3, 6, 7, 8, 9, 11];
const WIN_CHARGING: &[i64] = &[6, 7, 8, 9];
const WIN_FULLY_CHARGED: i64 = 3;

const POWERSHELL_SCRIPT: &str = r#"$wmi = @{ Namespace = 'root/wmi'; ErrorAction = 'SilentlyContinue' }
[ordered]@{
  battery = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1 EstimatedChargeRemaining, BatteryStatus, EstimatedRunTime
  status = Get-CimInstance @wmi -ClassName BatteryStatus | Select-Object -First 1 ChargeRate, DischargeRate, Charging, PowerOnline, RemainingCapacity
  full = Get-CimInstance @wmi -ClassName BatteryFullChargedCapacity | Select-Object -First 1 FullChargedCapacity
  static = Get-CimInstance @wmi -ClassName BatteryStaticData | Select-Object -First 1 DesignedCapacity
  cycles = Get-CimInstance @wmi -ClassName BatteryCycleCount | Select-Object -First 1 CycleCount
} | ConvertTo-Json -Compress"#;

/// Normalized host battery reading returned by an OS-specific reader.
#[derive(Debug, Clone, Default)]
pub struct BatteryReading {
    pub percent: Option<f64>,
    pub plugged: Option<bool>,
    pub charging: Option<bool>,
    pub full: Option<bool>,
    pub battery_w: Option<f64>,
    pub adapter_rated_w: Option<f64>,
    pub adapter_in_w: Option<f64>,
    pub system_load_w: Option<f64>,
    pub minutes_to_full: Option<i64>,
    pub minutes_to_empty: Option<i64>,
    pub health_percent: Option<f64>,
    pub cycle_count: Option<i64>,
}

/// Wire snapshot returned by `GET /api/battery`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BatterySnapshot {
    pub present: bool,
    pub percent: Option<i64>,
    pub state: Option<String>,
    pub plugged: Option<bool>,
    pub battery_w: Option<f64>,
    pub charge_w: Option<f64>,
    pub discharge_w: Option<f64>,
    pub adapter_rated_w: Option<f64>,
    pub adapter_in_w: Option<f64>,
    pub system_load_w: Option<f64>,
    pub minutes_to_full: Option<i64>,
    pub minutes_to_empty: Option<i64>,
    pub health_percent: Option<f64>,
    pub cycle_count: Option<i64>,
    pub source: Option<String>,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl BatterySnapshot {
    fn absent(source: Option<&str>, error: Option<String>, now: String) -> Self {
        Self {
            present: false,
            percent: None,
            state: None,
            plugged: None,
            battery_w: None,
            charge_w: None,
            discharge_w: None,
            adapter_rated_w: None,
            adapter_in_w: None,
            system_load_w: None,
            minutes_to_full: None,
            minutes_to_empty: None,
            health_percent: None,
            cycle_count: None,
            source: source.map(str::to_string),
            updated_at: now,
            error,
        }
    }

    fn from_reading(source: &str, r: &BatteryReading, now: String) -> Self {
        let state = derive_state(r);
        let battery_w = round_watts(r.battery_w);
        let charge_w = match battery_w {
            Some(w) if w > 0.0 => Some(w),
            _ => None,
        };
        let discharge_w = match battery_w {
            Some(w) if w < 0.0 => Some(-w),
            _ => None,
        };

        Self {
            present: true,
            percent: r.percent.map(|p| (p.round() as i64).clamp(0, 100)),
            state: Some(state.to_string()),
            plugged: r.plugged,
            battery_w,
            charge_w,
            discharge_w,
            adapter_rated_w: round_watts(r.adapter_rated_w),
            adapter_in_w: round_watts(r.adapter_in_w),
            system_load_w: round_watts(r.system_load_w),
            minutes_to_full: if state == "charging" { r.minutes_to_full } else { None },
            minutes_to_empty: if state == "discharging" {
                r.minutes_to_empty
            } else {
                None
            },
            health_percent: r.health_percent.map(|v| round_1_decimal(v) + 0.0),
            cycle_count: r.cycle_count,
            source: Some(source.to_string()),
            updated_at: now,
            error: None,
        }
    }
}

fn round_1_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn round_watts(value: Option<f64>) -> Option<f64> {
    value.map(|v| {
        let rounded = round_1_decimal(v);
        if rounded == 0.0 {
            0.0
        } else {
            rounded
        }
    })
}

fn derive_state(r: &BatteryReading) -> &'static str {
    if r.charging == Some(true) {
        return "charging";
    }
    if r.full == Some(true) {
        return "full";
    }
    if r.plugged == Some(true) {
        return "not_charging";
    }
    if r.plugged == Some(false) {
        return "discharging";
    }
    if r.charging == Some(false) {
        return "discharging";
    }
    "unknown"
}

fn truncate_error(msg: &str) -> String {
    let single_line = msg.replace(['\r', '\n'], " ");
    let trimmed = single_line.trim();
    let mut out = String::new();
    for ch in trimmed.chars().take(160) {
        out.push(ch);
    }
    out
}

/// Command execution output used for testable process invocation.
#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub mod async_trait_or_box {
    use std::future::Future;
    use std::pin::Pin;

    pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
}

/// Abstract process runner so tests can mock `ioreg` and `powershell` without spawning subprocesses.
pub trait CommandRunner: Send + Sync + std::fmt::Debug {
    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout: Duration,
    ) -> async_trait_or_box::BoxFuture<'a, Result<CmdOutput, String>>;
}

/// Production OS command runner via `tokio::process::Command`.
#[derive(Debug, Default)]
pub struct SystemCommandRunner;

impl CommandRunner for SystemCommandRunner {
    fn run<'a>(
        &'a self,
        program: &'a str,
        args: &'a [&'a str],
        timeout: Duration,
    ) -> async_trait_or_box::BoxFuture<'a, Result<CmdOutput, String>> {
        Box::pin(async move {
            let mut cmd = Command::new(program);
            cmd.args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let child = cmd
                .spawn()
                .map_err(|e| format!("failed to spawn {program}: {e}"))?;
            let output = tokio::time::timeout(timeout, child.wait_with_output())
                .await
                .map_err(|_| format!("{program} timed out after {}s", timeout.as_secs()))?
                .map_err(|e| format!("{program} wait error: {e}"))?;
            Ok(CmdOutput {
                success: output.status.success(),
                stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            })
        })
    }
}

/// OS battery reader backend.
#[derive(Debug, Clone)]
pub enum BatteryBackend {
    Mac,
    Linux { sysfs_root: PathBuf },
    Windows,
    Unsupported,
}

impl BatteryBackend {
    pub fn current_os() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "linux") {
            Self::Linux {
                sysfs_root: PathBuf::from("/sys/class/power_supply"),
            }
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Unsupported
        }
    }

    pub fn source(&self) -> Option<&'static str> {
        match self {
            Self::Mac => Some("macos"),
            Self::Linux { .. } => Some("linux"),
            Self::Windows => Some("windows"),
            Self::Unsupported => None,
        }
    }

    pub async fn read(&self, runner: &dyn CommandRunner) -> Result<Option<BatteryReading>, String> {
        match self {
            Self::Mac => read_mac_battery(runner).await,
            Self::Linux { sysfs_root } => Ok(read_linux_battery(sysfs_root)),
            Self::Windows => read_windows_battery(runner).await,
            Self::Unsupported => Ok(None),
        }
    }
}

/// Cached host battery service returning normalized snapshots for `GET /api/battery`.
#[derive(Debug)]
pub struct BatteryService {
    backend: BatteryBackend,
    runner: Arc<dyn CommandRunner>,
    cache: Mutex<Option<(Instant, BatterySnapshot)>>,
}

impl Default for BatteryService {
    fn default() -> Self {
        Self::new(
            BatteryBackend::current_os(),
            Arc::new(SystemCommandRunner),
        )
    }
}

impl BatteryService {
    pub fn new(backend: BatteryBackend, runner: Arc<dyn CommandRunner>) -> Self {
        Self {
            backend,
            runner,
            cache: Mutex::new(None),
        }
    }

    /// Return the current battery snapshot, serving the 5s cache unless `refresh` is set.
    pub async fn snapshot(&self, refresh: bool) -> BatterySnapshot {
        if !refresh {
            let guard = self.cache.lock().await;
            if let Some((captured_at, ref cached)) = *guard {
                if captured_at.elapsed() < CACHE_TTL {
                    return cached.clone();
                }
            }
        }

        let snap = self.probe_once().await;
        let mut guard = self.cache.lock().await;
        *guard = Some((Instant::now(), snap.clone()));
        snap
    }

    async fn probe_once(&self) -> BatterySnapshot {
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        let source = self.backend.source();
        match self.backend.read(self.runner.as_ref()).await {
            Ok(Some(reading)) => {
                BatterySnapshot::from_reading(source.unwrap_or("unknown"), &reading, now)
            }
            Ok(None) => BatterySnapshot::absent(source, None, now),
            Err(err) => BatterySnapshot::absent(source, Some(truncate_error(&err)), now),
        }
    }
}

async fn read_mac_battery(runner: &dyn CommandRunner) -> Result<Option<BatteryReading>, String> {
    let out = runner
        .run("ioreg", &["-rc", "AppleSmartBattery", "-a"], CMD_TIMEOUT)
        .await?;
    if !out.success {
        let detail = if !out.stderr.trim().is_empty() {
            out.stderr.trim()
        } else {
            out.stdout.trim()
        };
        return Err(format!("ioreg failed: {detail}"));
    }

    if out.stdout.trim().is_empty() {
        return Ok(None);
    }

    let root = decode_plist(&out.stdout)?;
    let first = match root {
        PlistValue::Array(items) => items.into_iter().next(),
        _ => None,
    };
    let Some(PlistValue::Dict(battery)) = first else {
        return Ok(None);
    };

    if matches!(battery.get("BatteryInstalled"), Some(PlistValue::Bool(false))) {
        return Ok(None);
    }

    let plugged = plist_bool(battery.get("ExternalConnected"));
    let amperage = plist_num(
        battery
            .get("InstantAmperage")
            .or_else(|| battery.get("Amperage")),
    );
    let voltage = plist_num(battery.get("Voltage"));
    let power_in = plist_num(plist_path(&battery, &["PowerTelemetryData", "SystemPowerIn"]));
    let load = plist_num(plist_path(&battery, &["PowerTelemetryData", "SystemLoad"]));

    let battery_w = match (amperage, voltage) {
        (Some(a), Some(v)) => Some(a * v / 1_000_000.0),
        _ => None,
    };

    let adapter_in_w = match power_in {
        None => None,
        Some(p) if p == 0.0 && plugged != Some(true) => None,
        Some(p) => Some(p / 1000.0),
    };

    Ok(Some(BatteryReading {
        percent: mac_percent(&battery),
        plugged,
        charging: plist_bool(battery.get("IsCharging")),
        full: plist_bool(battery.get("FullyCharged")),
        battery_w,
        adapter_rated_w: plist_num(plist_path(&battery, &["AdapterDetails", "Watts"])),
        adapter_in_w,
        system_load_w: load.map(|v| v / 1000.0),
        minutes_to_full: mac_minutes(battery.get("AvgTimeToFull")),
        minutes_to_empty: mac_minutes(battery.get("AvgTimeToEmpty")),
        health_percent: mac_health(&battery),
        cycle_count: plist_int(battery.get("CycleCount")),
    }))
}

fn mac_percent(battery: &BTreeMap<String, PlistValue>) -> Option<f64> {
    let current = plist_num(battery.get("CurrentCapacity"))?;
    let max = plist_num(battery.get("MaxCapacity"));
    match max {
        Some(m) if m > 100.0 => Some(current / m * 100.0),
        _ => Some(current),
    }
}

fn mac_health(battery: &BTreeMap<String, PlistValue>) -> Option<f64> {
    let full = plist_num(plist_path(battery, &["BatteryData", "NominalChargeCapacity"]))
        .or_else(|| {
            plist_num(
                plist_path(battery, &["BatteryData", "AppleRawMaxCapacity"])
                    .or_else(|| battery.get("AppleRawMaxCapacity")),
            )
        });
    let design = plist_num(
        plist_path(battery, &["BatteryData", "DesignCapacity"])
            .or_else(|| battery.get("DesignCapacity")),
    );
    match (full, design) {
        (Some(f), Some(d)) if d != 0.0 => Some(f / d * 100.0),
        _ => None,
    }
}

fn mac_minutes(val: Option<&PlistValue>) -> Option<i64> {
    let n = plist_int(val)?;
    (n >= 0 && n != UNKNOWN_MAC_MINUTES).then_some(n)
}

fn plist_path<'a>(dict: &'a BTreeMap<String, PlistValue>, path: &[&str]) -> Option<&'a PlistValue> {
    let mut cur = dict.get(*path.first()?)?;
    for seg in &path[1..] {
        match cur {
            PlistValue::Dict(map) => cur = map.get(*seg)?,
            _ => return None,
        }
    }
    Some(cur)
}

fn plist_num(val: Option<&PlistValue>) -> Option<f64> {
    match val? {
        PlistValue::Int(i) => Some(*i as f64),
        PlistValue::Real(f) => Some(*f),
        _ => None,
    }
}

fn plist_int(val: Option<&PlistValue>) -> Option<i64> {
    match val? {
        PlistValue::Int(i) => Some(*i),
        _ => None,
    }
}

fn plist_bool(val: Option<&PlistValue>) -> Option<bool> {
    match val? {
        PlistValue::Bool(b) => Some(*b),
        _ => None,
    }
}

/// Minimal XML Property List value tree used by `ioreg -a`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PlistValue {
    Dict(BTreeMap<String, PlistValue>),
    Array(Vec<PlistValue>),
    Int(i64),
    Real(f64),
    Bool(bool),
    Data(Vec<u8>),
    String(String),
}

/// Decode an Apple XML property list document (`<plist><dict|array>...</plist>`).
pub(crate) fn decode_plist(xml: &str) -> Result<PlistValue, String> {
    let mut parser = XmlCursor::new(xml);
    while let Some(tok) = parser.next_token()? {
        if let XmlToken::Open { name, empty } = tok {
            if name == "plist" {
                if empty {
                    return Err("Invalid property list".to_string());
                }
                let root = parser.read_next_value()?.ok_or("Invalid property list")?;
                return Ok(root);
            }
        }
    }
    Err("Invalid property list".to_string())
}

enum XmlToken<'a> {
    Open { name: &'a str, empty: bool },
    Close { name: &'a str },
    Text(&'a str),
}

struct XmlCursor<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> XmlCursor<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn next_token(&mut self) -> Result<Option<XmlToken<'a>>, String> {
        loop {
            if self.pos >= self.src.len() {
                return Ok(None);
            }
            let rest = &self.src[self.pos..];
            if rest.starts_with('<') {
                if rest.starts_with("<!--") {
                    let end = rest.find("-->").ok_or("Invalid property list")?;
                    self.pos += end + 3;
                    continue;
                }
                if rest.starts_with("<?") {
                    let end = rest.find("?>").ok_or("Invalid property list")?;
                    self.pos += end + 2;
                    continue;
                }
                if rest.starts_with("<!") {
                    let end = rest.find('>').ok_or("Invalid property list")?;
                    self.pos += end + 1;
                    continue;
                }
                let end = rest.find('>').ok_or("Invalid property list")?;
                let tag_body = &rest[1..end];
                self.pos += end + 1;
                let trimmed = tag_body.trim();
                if let Some(close_name) = trimmed.strip_prefix('/') {
                    return Ok(Some(XmlToken::Close {
                        name: close_name.trim(),
                    }));
                }
                let (inner, empty) = match trimmed.strip_suffix('/') {
                    Some(s) => (s.trim_end(), true),
                    None => (trimmed, false),
                };
                let name = inner
                    .split(|c: char| c.is_ascii_whitespace())
                    .next()
                    .unwrap_or("");
                if name.is_empty() {
                    return Err("Invalid property list".to_string());
                }
                return Ok(Some(XmlToken::Open { name, empty }));
            } else {
                let next_lt = rest.find('<').unwrap_or(rest.len());
                let text = &rest[..next_lt];
                self.pos += next_lt;
                if text.trim().is_empty() {
                    continue;
                }
                return Ok(Some(XmlToken::Text(text)));
            }
        }
    }

    fn read_next_value(&mut self) -> Result<Option<PlistValue>, String> {
        loop {
            let Some(tok) = self.next_token()? else {
                return Ok(None);
            };
            match tok {
                XmlToken::Text(_) => continue,
                XmlToken::Close { .. } => return Err("Invalid property list".to_string()),
                XmlToken::Open { name, empty } => return self.parse_element(name, empty).map(Some),
            }
        }
    }

    fn parse_element(&mut self, name: &str, empty: bool) -> Result<PlistValue, String> {
        match name {
            "true" => {
                if !empty {
                    self.expect_close("true")?;
                }
                Ok(PlistValue::Bool(true))
            }
            "false" => {
                if !empty {
                    self.expect_close("false")?;
                }
                Ok(PlistValue::Bool(false))
            }
            "dict" => {
                let mut map = BTreeMap::new();
                if empty {
                    return Ok(PlistValue::Dict(map));
                }
                loop {
                    let key = match self.next_token()? {
                        Some(XmlToken::Close { name: "dict" }) => break,
                        Some(XmlToken::Open {
                            name: "key",
                            empty: key_empty,
                        }) => {
                            if key_empty {
                                String::new()
                            } else {
                                self.read_text_until("key")?
                            }
                        }
                        _ => return Err("Invalid property list".to_string()),
                    };
                    let val = self.read_next_value()?.ok_or("Invalid property list")?;
                    map.insert(key, val);
                }
                Ok(PlistValue::Dict(map))
            }
            "array" => {
                let mut items = Vec::new();
                if empty {
                    return Ok(PlistValue::Array(items));
                }
                loop {
                    match self.next_token()? {
                        Some(XmlToken::Close { name: "array" }) => break,
                        Some(XmlToken::Open { name: child, empty: child_empty }) => {
                            items.push(self.parse_element(child, child_empty)?);
                        }
                        _ => return Err("Invalid property list".to_string()),
                    }
                }
                Ok(PlistValue::Array(items))
            }
            "integer" => {
                let raw = if empty {
                    String::new()
                } else {
                    self.read_text_until("integer")?
                };
                let trimmed = raw.trim();
                let parsed = if let Ok(v) = trimmed.parse::<i64>() {
                    v
                } else if let Ok(u) = trimmed.parse::<u64>() {
                    u as i64
                } else {
                    return Err("Invalid property list".to_string());
                };
                Ok(PlistValue::Int(parsed))
            }
            "real" => {
                let raw = if empty {
                    String::new()
                } else {
                    self.read_text_until("real")?
                };
                let v = raw
                    .trim()
                    .parse::<f64>()
                    .map_err(|_| "Invalid property list".to_string())?;
                Ok(PlistValue::Real(v))
            }
            "data" => {
                let raw = if empty {
                    String::new()
                } else {
                    self.read_text_until("data")?
                };
                let cleaned: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(cleaned)
                    .map_err(|_| "Invalid property list".to_string())?;
                Ok(PlistValue::Data(bytes))
            }
            "string" | "date" => {
                let raw = if empty {
                    String::new()
                } else {
                    self.read_text_until(name)?
                };
                Ok(PlistValue::String(decode_xml_entities(&raw)))
            }
            other => Err(format!("Unsupported plist element <{other}>")),
        }
    }

    fn read_text_until(&mut self, tag: &str) -> Result<String, String> {
        let mut buf = String::new();
        loop {
            match self.next_token()? {
                Some(XmlToken::Text(t)) => buf.push_str(t),
                Some(XmlToken::Close { name }) if name == tag => return Ok(buf),
                _ => return Err("Invalid property list".to_string()),
            }
        }
    }

    fn expect_close(&mut self, tag: &str) -> Result<(), String> {
        match self.next_token()? {
            Some(XmlToken::Close { name }) if name == tag => Ok(()),
            _ => Err("Invalid property list".to_string()),
        }
    }
}

fn decode_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
}

fn read_linux_battery(base_path: &Path) -> Option<BatteryReading> {
    let entries = std::fs::read_dir(base_path).ok()?;
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    let mut battery_dir: Option<PathBuf> = None;
    let mut sources: Vec<bool> = Vec::new();

    for supply in dirs {
        if sysfs_value(&supply, "scope").as_deref() == Some("Device") {
            continue;
        }
        let kind = sysfs_value(&supply, "type");
        if kind.as_deref() == Some("Battery") {
            if battery_dir.is_none() {
                battery_dir = Some(supply);
            }
        } else if matches!(kind.as_deref(), Some("Mains"))
            || kind.as_deref().is_some_and(|k| k.starts_with("USB"))
        {
            sources.push(sysfs_value(&supply, "online").as_deref() == Some("1"));
        }
    }

    let battery = battery_dir?;
    let status = sysfs_value(&battery, "status");
    let voltage = sysfs_number(&battery, "voltage_now");
    let current = sysfs_number(&battery, "current_now");
    let power = sysfs_number(&battery, "power_now").or_else(|| match (current, voltage) {
        (Some(c), Some(v)) => Some(c * v / 1_000_000.0),
        _ => None,
    });

    let (now, full, design, rate_raw) = if sysfs_number(&battery, "energy_now").is_some() {
        (
            sysfs_number(&battery, "energy_now"),
            sysfs_number(&battery, "energy_full"),
            sysfs_number(&battery, "energy_full_design"),
            power,
        )
    } else {
        (
            sysfs_number(&battery, "charge_now"),
            sysfs_number(&battery, "charge_full"),
            sysfs_number(&battery, "charge_full_design"),
            current,
        )
    };
    let rate = rate_raw.and_then(|r| (r != 0.0).then(|| r.abs()));

    let percent = sysfs_number(&battery, "capacity").or_else(|| match (now, full) {
        (Some(n), Some(f)) if f != 0.0 => Some(n / f * 100.0),
        _ => None,
    });
    let cycles = sysfs_number(&battery, "cycle_count");

    let plugged = if sources.is_empty() {
        linux_plugged_from_status(status.as_deref())
    } else {
        Some(sources.iter().any(|&on| on))
    };

    let (charging, full_flag) = match status.as_deref() {
        None | Some("Unknown") => (None, None),
        Some(s) => (Some(s == "Charging"), Some(s == "Full")),
    };

    let battery_w = power.map(|p| match status.as_deref() {
        Some("Charging") => p.abs() / 1_000_000.0,
        Some("Discharging") => -p.abs() / 1_000_000.0,
        _ => p / 1_000_000.0,
    });

    Some(BatteryReading {
        percent,
        plugged,
        charging,
        full: full_flag,
        battery_w,
        adapter_rated_w: None,
        adapter_in_w: None,
        system_load_w: None,
        minutes_to_full: match (rate, now, full) {
            (Some(r), Some(n), Some(f)) => Some(((f - n).max(0.0) / r * 60.0).round() as i64),
            _ => None,
        },
        minutes_to_empty: match (rate, now) {
            (Some(r), Some(n)) => Some((n / r * 60.0).round() as i64),
            _ => None,
        },
        health_percent: match (full, design) {
            (Some(f), Some(d)) if d != 0.0 => Some(f / d * 100.0),
            _ => None,
        },
        cycle_count: cycles.map(|c| c as i64),
    })
}

fn linux_plugged_from_status(status: Option<&str>) -> Option<bool> {
    match status {
        Some("Charging" | "Full" | "Not charging") => Some(true),
        Some("Discharging") => Some(false),
        _ => None,
    }
}

fn sysfs_value(supply: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(supply.join(name))
        .ok()
        .map(|s| s.trim().to_string())
}

fn sysfs_number(supply: &Path, name: &str) -> Option<f64> {
    sysfs_value(supply, name)?.parse::<f64>().ok()
}

async fn read_windows_battery(runner: &dyn CommandRunner) -> Result<Option<BatteryReading>, String> {
    let out = runner
        .run(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-Command", POWERSHELL_SCRIPT],
            CMD_TIMEOUT,
        )
        .await?;
    if !out.success {
        let detail = if !out.stderr.trim().is_empty() {
            out.stderr.trim()
        } else {
            out.stdout.trim()
        };
        return Err(format!("PowerShell failed: {detail}"));
    }

    let data: serde_json::Value =
        serde_json::from_str(&out.stdout).map_err(|_| "PowerShell returned invalid JSON".to_string())?;
    let Some(battery) = data.get("battery").and_then(|v| v.as_object()) else {
        return Ok(None);
    };

    let status = data.get("status").and_then(|v| v.as_object());
    let code = battery.get("BatteryStatus").and_then(|v| v.as_i64());
    let charge_rate = status.and_then(|s| s.get("ChargeRate")).and_then(|v| v.as_i64());
    let discharge_rate = status
        .and_then(|s| s.get("DischargeRate"))
        .and_then(|v| v.as_i64());
    let remaining = status
        .and_then(|s| s.get("RemainingCapacity"))
        .and_then(|v| v.as_i64());
    let full = data
        .get("full")
        .and_then(|v| v.get("FullChargedCapacity"))
        .and_then(|v| v.as_i64());
    let design = data
        .get("static")
        .and_then(|v| v.get("DesignedCapacity"))
        .and_then(|v| v.as_i64());
    let run_time = battery.get("EstimatedRunTime").and_then(|v| v.as_i64());
    let percent = battery
        .get("EstimatedChargeRemaining")
        .and_then(|v| v.as_i64());

    let plugged = status
        .and_then(|s| s.get("PowerOnline"))
        .and_then(|v| v.as_bool())
        .or_else(|| code.map(|c| WIN_ON_AC.contains(&c)));
    let charging = status
        .and_then(|s| s.get("Charging"))
        .and_then(|v| v.as_bool())
        .or_else(|| code.map(|c| WIN_CHARGING.contains(&c)));

    let battery_w = match (charge_rate, discharge_rate) {
        (Some(c), _) if c > 0 => Some(c as f64 / 1000.0),
        (_, Some(d)) if d > 0 => Some(-(d as f64) / 1000.0),
        (None, None) => None,
        _ => Some(0.0),
    };

    let minutes_to_full = match (charge_rate, remaining, full) {
        (Some(c), Some(rem), Some(f)) if c > 0 => {
            Some(((f - rem).max(0) as f64 / c as f64 * 60.0).round() as i64)
        }
        _ => None,
    };

    Ok(Some(BatteryReading {
        percent: percent.map(|p| p as f64),
        plugged,
        charging,
        full: code.map(|c| c == WIN_FULLY_CHARGED),
        battery_w,
        adapter_rated_w: None,
        adapter_in_w: None,
        system_load_w: None,
        minutes_to_full,
        minutes_to_empty: run_time.filter(|&rt| rt < UNKNOWN_WIN_RUN_TIME),
        health_percent: match (full, design) {
            (Some(f), Some(d)) if d != 0 => Some(f as f64 / d as f64 * 100.0),
            _ => None,
        },
        cycle_count: data
            .get("cycles")
            .and_then(|v| v.get("CycleCount"))
            .and_then(|v| v.as_i64()),
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::TempDir;

    #[derive(Debug)]
    struct MockRunner {
        responses: std::sync::Mutex<VecDeque<Result<CmdOutput, String>>>,
        calls: AtomicUsize,
        seen: std::sync::Mutex<Vec<(String, Vec<String>)>>,
    }

    impl MockRunner {
        fn with_stdout(stdout: impl Into<String>) -> Self {
            Self::with_results(vec![Ok(CmdOutput {
                success: true,
                stdout: stdout.into(),
                stderr: String::new(),
            })])
        }

        fn with_results(results: Vec<Result<CmdOutput, String>>) -> Self {
            Self {
                responses: std::sync::Mutex::new(results.into_iter().collect()),
                calls: AtomicUsize::new(0),
                seen: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }

        fn last_command(&self) -> Option<(String, Vec<String>)> {
            self.seen.lock().unwrap().last().cloned()
        }
    }

    impl CommandRunner for MockRunner {
        fn run<'a>(
            &'a self,
            program: &'a str,
            args: &'a [&'a str],
            _timeout: Duration,
        ) -> async_trait_or_box::BoxFuture<'a, Result<CmdOutput, String>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.seen.lock().unwrap().push((
                program.to_string(),
                args.iter().map(|s| s.to_string()).collect(),
            ));
            let next = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| {
                    Ok(CmdOutput {
                        success: true,
                        stdout: String::new(),
                        stderr: String::new(),
                    })
                });
            Box::pin(async move { next })
        }
    }

    const ADAPTER_96W: &str = r#"<dict>
			<key>AdapterID</key>
			<integer>0</integer>
			<key>AdapterVoltage</key>
			<integer>20000</integer>
			<key>Current</key>
			<integer>4700</integer>
			<key>Description</key>
			<string>pd charger</string>
			<key>FamilyCode</key>
			<integer>-536854528</integer>
			<key>IsWireless</key>
			<false/>
			<key>UsbHvcHvcIndex</key>
			<integer>2</integer>
			<key>Watts</key>
			<integer>96</integer>
		</dict>"#;

    fn ioreg_fixture(top: &[(&str, &str)], telemetry: &[(&str, &str)]) -> String {
        let mut xml = include_str!("../tests/fixtures/ioreg-battery.xml").to_string();
        for (depth, values) in [(2usize, top), (3usize, telemetry)] {
            let indent = "\t".repeat(depth);
            for (key, value) in values {
                let needle = format!("\n{indent}<key>{key}</key>\n{indent}");
                let start = xml
                    .find(&needle)
                    .unwrap_or_else(|| panic!("fixture missing {key} at depth {depth}"));
                let val_start = start + needle.len();
                let rest = &xml[val_start..];
                let val_len = if rest.starts_with("<dict>") {
                    let end_marker = format!("\n{indent}</dict>");
                    rest.find(&end_marker).unwrap() + end_marker.len()
                } else {
                    rest.find('\n').unwrap_or(rest.len())
                };
                xml.replace_range(val_start..val_start + val_len, value);
            }
        }
        xml
    }

    fn write_supply(root: &Path, name: &str, files: &[(&str, &str)]) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for (file, value) in files {
            std::fs::write(dir.join(file), format!("{value}\n")).unwrap();
        }
    }

    #[tokio::test]
    async fn macos_discharging_reads_ioreg_plist() {
        let runner = Arc::new(MockRunner::with_stdout(ioreg_fixture(&[], &[])));
        let svc = BatteryService::new(BatteryBackend::Mac, runner.clone());
        let snap = svc.snapshot(false).await;

        assert!(snap.present);
        assert_eq!(snap.percent, Some(83));
        assert_eq!(snap.state.as_deref(), Some("discharging"));
        assert_eq!(snap.plugged, Some(false));
        assert_eq!(snap.battery_w, Some(-8.3));
        assert_eq!(snap.charge_w, None);
        assert_eq!(snap.discharge_w, Some(8.3));
        assert_eq!(snap.adapter_rated_w, None);
        assert_eq!(snap.adapter_in_w, None);
        assert_eq!(snap.system_load_w, Some(8.3));
        assert_eq!(snap.minutes_to_full, None);
        assert_eq!(snap.minutes_to_empty, Some(309));
        assert_eq!(snap.health_percent, Some(81.4));
        assert_eq!(snap.cycle_count, Some(1108));
        assert_eq!(snap.source.as_deref(), Some("macos"));
        assert_eq!(snap.error, None);
        assert_eq!(
            runner.last_command(),
            Some((
                "ioreg".to_string(),
                vec!["-rc".into(), "AppleSmartBattery".into(), "-a".into()]
            ))
        );
    }

    #[tokio::test]
    async fn macos_charging_reports_power_in_and_time_to_full() {
        let xml = ioreg_fixture(
            &[
                ("ExternalConnected", "<true/>"),
                ("IsCharging", "<true/>"),
                ("InstantAmperage", "<integer>3500</integer>"),
                ("Amperage", "<integer>3400</integer>"),
                ("Voltage", "<integer>12600</integer>"),
                ("AvgTimeToFull", "<integer>45</integer>"),
                ("AvgTimeToEmpty", "<integer>65535</integer>"),
                ("AdapterDetails", ADAPTER_96W),
            ],
            &[
                ("SystemPowerIn", "<integer>52140</integer>"),
                ("SystemLoad", "<integer>8040</integer>"),
            ],
        );
        let svc = BatteryService::new(BatteryBackend::Mac, Arc::new(MockRunner::with_stdout(xml)));
        let snap = svc.snapshot(false).await;

        assert_eq!(snap.state.as_deref(), Some("charging"));
        assert_eq!(snap.plugged, Some(true));
        assert_eq!(snap.battery_w, Some(44.1));
        assert_eq!(snap.charge_w, Some(44.1));
        assert_eq!(snap.discharge_w, None);
        assert_eq!(snap.adapter_rated_w, Some(96.0));
        assert_eq!(snap.adapter_in_w, Some(52.1));
        assert_eq!(snap.system_load_w, Some(8.0));
        assert_eq!(snap.minutes_to_full, Some(45));
        assert_eq!(snap.minutes_to_empty, None);
    }

    #[tokio::test]
    async fn macos_plugged_held_is_not_charging_and_mah_becomes_percent() {
        let xml = ioreg_fixture(
            &[
                ("ExternalConnected", "<true/>"),
                ("CurrentCapacity", "<integer>3169</integer>"),
                ("MaxCapacity", "<integer>4019</integer>"),
                ("InstantAmperage", "<integer>0</integer>"),
                ("AdapterDetails", ADAPTER_96W),
            ],
            &[("SystemPowerIn", "<integer>11020</integer>")],
        );
        let svc = BatteryService::new(BatteryBackend::Mac, Arc::new(MockRunner::with_stdout(xml)));
        let snap = svc.snapshot(false).await;

        assert_eq!(snap.state.as_deref(), Some("not_charging"));
        assert_eq!(snap.percent, Some(79));
        assert_eq!(snap.battery_w, Some(0.0));
        assert_eq!(snap.minutes_to_full, None);
        assert_eq!(snap.minutes_to_empty, None);
    }

    #[tokio::test]
    async fn macos_absent_and_errors_and_cache() {
        let runner = Arc::new(MockRunner::with_results(vec![
            Ok(CmdOutput {
                success: true,
                stdout: String::new(),
                stderr: String::new(),
            }),
            Ok(CmdOutput {
                success: false,
                stdout: String::new(),
                stderr: "ioreg: no such class".into(),
            }),
            Ok(CmdOutput {
                success: true,
                stdout: "<?xml version=\"1.0\"?><plist><array><dict><key>CurrentCapacity".into(),
                stderr: String::new(),
            }),
        ]));
        let svc = BatteryService::new(BatteryBackend::Mac, runner.clone());

        let absent = svc.snapshot(false).await;
        assert!(!absent.present);
        assert_eq!(absent.source.as_deref(), Some("macos"));
        assert_eq!(absent.error, None);

        // Cached hit skips runner
        let cached = svc.snapshot(false).await;
        assert_eq!(cached, absent);
        assert_eq!(runner.call_count(), 1);

        // Refresh bypasses cache -> failure
        let failed = svc.snapshot(true).await;
        assert!(!failed.present);
        assert_eq!(failed.error.as_deref(), Some("ioreg failed: ioreg: no such class"));

        let malformed = svc.snapshot(true).await;
        assert!(!malformed.present);
        assert_eq!(malformed.error.as_deref(), Some("Invalid property list"));
        assert_eq!(runner.call_count(), 3);
    }

    #[tokio::test]
    async fn linux_discharging_charging_full_usb_and_absent() {
        let tmp = TempDir::new().unwrap();
        write_supply(tmp.path(), "AC", &[("type", "Mains"), ("online", "0")]);
        write_supply(
            tmp.path(),
            "Acme_Mouse_battery",
            &[("type", "Battery"), ("scope", "Device"), ("status", "Charging"), ("capacity", "12")],
        );
        write_supply(
            tmp.path(),
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("capacity", "64"),
                ("power_now", "9800000"),
                ("voltage_now", "11900000"),
                ("energy_now", "32000000"),
                ("energy_full", "50000000"),
                ("energy_full_design", "57000000"),
                ("cycle_count", "312"),
            ],
        );

        let svc = BatteryService::new(
            BatteryBackend::Linux {
                sysfs_root: tmp.path().to_path_buf(),
            },
            Arc::new(MockRunner::with_results(vec![])),
        );
        let snap = svc.snapshot(true).await;
        assert!(snap.present);
        assert_eq!(snap.percent, Some(64));
        assert_eq!(snap.state.as_deref(), Some("discharging"));
        assert_eq!(snap.plugged, Some(false));
        assert_eq!(snap.battery_w, Some(-9.8));
        assert_eq!(snap.discharge_w, Some(9.8));
        assert_eq!(snap.minutes_to_empty, Some(196));
        assert_eq!(snap.health_percent, Some(87.7));
        assert_eq!(snap.cycle_count, Some(312));
        assert_eq!(snap.source.as_deref(), Some("linux"));

        // Switch to USB-C Not charging without BAT0
        std::fs::remove_dir_all(tmp.path().join("BAT0")).unwrap();
        write_supply(tmp.path(), "ucsi-source-psy-USBC000:001", &[("type", "USB"), ("online", "1")]);
        write_supply(
            tmp.path(),
            "BAT1",
            &[
                ("type", "Battery"),
                ("status", "Charging"),
                ("capacity", "66"),
                ("current_now", "2000000"),
                ("voltage_now", "12500000"),
                ("charge_now", "3000000"),
                ("charge_full", "4500000"),
                ("charge_full_design", "5000000"),
            ],
        );
        let charging = svc.snapshot(true).await;
        assert_eq!(charging.state.as_deref(), Some("charging"));
        assert_eq!(charging.plugged, Some(true));
        assert_eq!(charging.battery_w, Some(25.0));
        assert_eq!(charging.minutes_to_full, Some(45));
        assert_eq!(charging.health_percent, Some(90.0));

        // No battery -> absent
        std::fs::remove_dir_all(tmp.path().join("BAT1")).unwrap();
        let absent = svc.snapshot(true).await;
        assert!(!absent.present);
        assert_eq!(absent.source.as_deref(), Some("linux"));
        assert_eq!(absent.error, None);
    }

    #[tokio::test]
    async fn windows_discharging_charging_fallback_and_errors() {
        let discharging_json = serde_json::json!({
            "battery": {"EstimatedChargeRemaining": 71, "BatteryStatus": 1, "EstimatedRunTime": 182},
            "status": {"ChargeRate": 0, "DischargeRate": 11240, "Charging": false, "PowerOnline": false, "RemainingCapacity": 35000},
            "full": {"FullChargedCapacity": 48000},
            "static": {"DesignedCapacity": 54000},
            "cycles": {"CycleCount": 240}
        }).to_string();
        let charging_json = serde_json::json!({
            "battery": {"EstimatedChargeRemaining": 50, "BatteryStatus": 6, "EstimatedRunTime": 71582788},
            "status": {"ChargeRate": 30000, "DischargeRate": 0, "Charging": true, "PowerOnline": true, "RemainingCapacity": 24000},
            "full": {"FullChargedCapacity": 48000},
            "static": null,
            "cycles": null
        }).to_string();
        let fallback_json = serde_json::json!({
            "battery": {"EstimatedChargeRemaining": 100, "BatteryStatus": 3, "EstimatedRunTime": 71582788},
            "status": null,
            "full": null,
            "static": null,
            "cycles": null
        }).to_string();

        let runner = Arc::new(MockRunner::with_results(vec![
            Ok(CmdOutput { success: true, stdout: discharging_json, stderr: String::new() }),
            Ok(CmdOutput { success: true, stdout: charging_json, stderr: String::new() }),
            Ok(CmdOutput { success: true, stdout: fallback_json, stderr: String::new() }),
            Ok(CmdOutput { success: true, stdout: "Get-CimInstance : Access denied".into(), stderr: String::new() }),
        ]));
        let svc = BatteryService::new(BatteryBackend::Windows, runner);

        let d = svc.snapshot(true).await;
        assert!(d.present);
        assert_eq!(d.percent, Some(71));
        assert_eq!(d.state.as_deref(), Some("discharging"));
        assert_eq!(d.battery_w, Some(-11.2));
        assert_eq!(d.discharge_w, Some(11.2));
        assert_eq!(d.minutes_to_empty, Some(182));
        assert_eq!(d.health_percent, Some(88.9));
        assert_eq!(d.cycle_count, Some(240));

        let c = svc.snapshot(true).await;
        assert_eq!(c.state.as_deref(), Some("charging"));
        assert_eq!(c.charge_w, Some(30.0));
        assert_eq!(c.minutes_to_full, Some(48));
        assert_eq!(c.minutes_to_empty, None);

        let f = svc.snapshot(true).await;
        assert_eq!(f.state.as_deref(), Some("full"));
        assert_eq!(f.plugged, Some(true));
        assert_eq!(f.battery_w, None);

        let err = svc.snapshot(true).await;
        assert!(!err.present);
        assert_eq!(err.error.as_deref(), Some("PowerShell returned invalid JSON"));
    }
}
