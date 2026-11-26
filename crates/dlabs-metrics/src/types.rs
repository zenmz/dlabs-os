//! Core metrics data models, serialization, and duration utilities (JSON contract of metricsd).

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;

/// Host metrics snapshot at a point in time.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Sample {
    /// Unix timestamp in seconds.
    pub ts: i64,
    pub cpu_pct: f64,
    /// Bucket peak, history only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cpu_max: f64,
    /// Per-core utilization percentage (index = core number).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub per_cpu_pct: Vec<f64>,
    pub ram: Usage,
    /// Bucket peak, history only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ram_max: f64,
    pub swap: Usage,
    pub disk: Usage,
    #[serde(default)]
    pub net: NetUsage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub procs: Option<Arc<ProcTop>>,
    /// History bucket made only of v1 rows: swap and net were not recorded.
    #[serde(default, skip_serializing_if = "is_false")]
    pub legacy: bool,
}

impl Sample {
    /// Totals only: drops per-core, per-interface and process detail without allocating.
    pub fn lean(&self) -> Sample {
        Sample {
            per_cpu_pct: Vec::new(),
            net: self.net.totals(),
            procs: None,
            ..*self
        }
    }
}

/// Resource usage in bytes and percentage (RAM, swap, disk).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
    pub pct: f64,
}

/// Network throughput summed over physical interfaces, plus per-interface detail.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct NetUsage {
    pub rx_bps: f64,
    pub tx_bps: f64,
    /// Bytes since boot.
    pub rx_total: u64,
    pub tx_total: u64,
    /// Bucket peak, history only.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rx_max: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tx_max: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ifaces: Vec<IfaceUsage>,
}

impl NetUsage {
    fn totals(&self) -> NetUsage {
        NetUsage {
            ifaces: Vec::new(),
            ..*self
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct IfaceUsage {
    pub name: String,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub rx_total: u64,
    pub tx_total: u64,
}

/// One row of the top-process table; CPU is top-style (100 = one full core).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f64,
    pub rss: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ProcTop {
    pub ts: i64,
    pub count: usize,
    /// `null` until two refreshes allow a CPU delta.
    pub by_cpu: Option<Vec<ProcInfo>>,
    pub by_mem: Vec<ProcInfo>,
}

/// One threshold breach; `ended_at` is `None` while it is still ongoing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Event {
    pub id: i64,
    pub metric: String,
    pub threshold: f64,
    pub peak: f64,
    pub started_at: i64,
    pub ended_at: Option<i64>,
}

/// Host metadata; model/cores are read once, interfaces reflect the current physical NICs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostInfo {
    pub model: String,
    pub cores: usize,
    pub mount: String,
    pub interval_ms: u64,
    pub interfaces: Vec<String>,
    pub processes: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Rounds float value to 2 decimal places. Returns 0.0 for NaN or Infinity.
pub fn round2(val: f64) -> f64 {
    if val.is_nan() || val.is_infinite() {
        0.0
    } else {
        (val * 100.0).round() / 100.0
    }
}

/// Error returned when duration string parsing fails.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DurationParseError {
    #[error("empty duration string")]
    Empty,
    #[error("invalid duration format: {0}")]
    InvalidFormat(String),
}

/// Parses Go `time.ParseDuration` strings (e.g. "1.5s", "300ms", "1h30m"); negative values are rejected.
pub fn parse_duration(s: &str) -> Result<Duration, DurationParseError> {
    let bad = || DurationParseError::InvalidFormat(s.to_string());
    let mut rest = s.trim();
    if rest.is_empty() {
        return Err(DurationParseError::Empty);
    }
    if let Some(r) = rest.strip_prefix('+') {
        rest = r;
    } else if rest.starts_with('-') {
        return Err(bad());
    }
    if rest == "0" {
        return Ok(Duration::ZERO);
    }
    if rest.is_empty() {
        return Err(bad());
    }

    let mut total_ns: u128 = 0;
    while !rest.is_empty() {
        let int_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        let int_part = &rest[..int_len];
        rest = &rest[int_len..];
        let mut frac_part = "";
        if let Some(r) = rest.strip_prefix('.') {
            let frac_len = r.bytes().take_while(u8::is_ascii_digit).count();
            frac_part = &r[..frac_len];
            rest = &r[frac_len..];
        }
        if int_part.is_empty() && frac_part.is_empty() {
            return Err(bad());
        }
        let unit_len = rest
            .char_indices()
            .find(|(_, c)| *c == '.' || c.is_ascii_digit())
            .map_or(rest.len(), |(i, _)| i);
        let unit_ns: u128 = match &rest[..unit_len] {
            "ns" => 1,
            "us" | "µs" | "μs" => 1_000,
            "ms" => 1_000_000,
            "s" => 1_000_000_000,
            "m" => 60_000_000_000,
            "h" => 3_600_000_000_000,
            _ => return Err(bad()),
        };
        rest = &rest[unit_len..];

        let int: u128 = if int_part.is_empty() {
            0
        } else {
            int_part.parse().map_err(|_| bad())?
        };
        let mut ns = int.checked_mul(unit_ns).ok_or_else(bad)?;
        let mut scale = unit_ns;
        for d in frac_part.bytes().take(30) {
            scale /= 10;
            if scale == 0 {
                break;
            }
            ns += u128::from(d - b'0') * scale;
        }
        total_ns = total_ns.checked_add(ns).ok_or_else(bad)?;
    }

    // Go durations are int64 nanoseconds
    if total_ns > i64::MAX as u128 {
        return Err(bad());
    }
    Ok(Duration::from_nanos(total_ns as u64))
}

/// Parses a history/events range: Go durations plus whole days ("7d") and weeks ("2w"); must be positive.
pub fn parse_range(v: &str) -> Result<Duration, DurationParseError> {
    let bad = || DurationParseError::InvalidFormat(v.to_string());
    if v.len() > 1 && (v.ends_with('d') || v.ends_with('w')) {
        let (count, unit) = v.split_at(v.len() - 1);
        let k: i64 = count.parse().map_err(|_| bad())?;
        // 10 years bounds the multiplication; retention is far shorter anyway
        if !(1..=3650).contains(&k) {
            return Err(bad());
        }
        let days = if unit == "w" { k * 7 } else { k };
        return Ok(Duration::from_secs(days as u64 * 86_400));
    }
    match parse_duration(v) {
        Ok(d) if !d.is_zero() => Ok(d),
        Ok(_) => Err(bad()),
        Err(e) => Err(e),
    }
}

/// Caps a history response so a long range with a tiny step cannot return hundreds of thousands of rows.
pub const MAX_BUCKETS: u32 = 1500;

/// Picks the requested step, defaulting to ~300 points, never finer than the persist cadence or `MAX_BUCKETS`.
pub fn history_step(range: Duration, requested: &str, persist_every: Duration) -> Duration {
    let mut step = parse_range(requested).unwrap_or(range / 300);
    step = step
        .max(persist_every)
        .max(range / MAX_BUCKETS)
        .max(Duration::from_secs(1));
    if step.subsec_nanos() != 0 {
        step = Duration::from_secs(step.as_secs() + 1);
    }
    step
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn test_round2() {
        assert_eq!(round2(12.3456), 12.35);
        assert_eq!(round2(12.3444), 12.34);
        assert_eq!(round2(f64::NAN), 0.0);
        assert_eq!(round2(f64::INFINITY), 0.0);
    }

    #[test]
    fn parse_duration_follows_go_syntax() {
        assert_eq!(parse_duration("1s").unwrap(), Duration::from_secs(1));
        assert_eq!(parse_duration("15s").unwrap(), Duration::from_secs(15));
        assert_eq!(parse_duration("5m").unwrap(), Duration::from_secs(300));
        assert_eq!(parse_duration("168h").unwrap(), Duration::from_secs(168 * 3600));
        assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(5400));
        assert_eq!(parse_duration("300ms").unwrap(), Duration::from_millis(300));
        assert_eq!(parse_duration("1.5s").unwrap(), Duration::from_millis(1500));
        assert_eq!(parse_duration("0").unwrap(), Duration::ZERO);

        for bad in ["", "abc", "10", "7d", "-1s", "1x", ".s"] {
            assert!(parse_duration(bad).is_err(), "{bad} accepted");
        }
    }

    #[test]
    fn parse_range_accepts_days_weeks_and_go_durations() {
        let cases = [
            ("7d", Duration::from_secs(7 * 86_400)),
            ("2w", Duration::from_secs(14 * 86_400)),
            ("90m", Duration::from_secs(90 * 60)),
            ("1h", Duration::from_secs(3600)),
        ];
        for (input, want) in cases {
            assert_eq!(parse_range(input).unwrap(), want, "{input}");
        }
        for bad in ["", "d", "-1h", "0d", "abc"] {
            assert!(parse_range(bad).is_err(), "{bad} accepted");
        }
    }

    #[test]
    fn parse_range_rejects_overflowing_counts() {
        for bad in ["300000d", "99999999999w"] {
            assert!(parse_range(bad).is_err(), "{bad} accepted");
        }
    }

    #[test]
    fn history_step_is_bounded_by_persist_cadence_and_bucket_cap() {
        let persist = Duration::from_secs(5);
        assert_eq!(history_step(Duration::from_secs(3600), "1s", persist), persist);
        let week = Duration::from_secs(7 * 86_400);
        assert!(history_step(week, "1s", persist) >= week / MAX_BUCKETS);
        assert_eq!(
            history_step(Duration::from_secs(86_400), "", persist),
            Duration::from_secs(288)
        );
    }

    #[test]
    fn lean_sample_drops_detail_and_history_fields_serialize_only_when_set() {
        let s = Sample {
            ts: 1,
            per_cpu_pct: vec![1.0],
            net: NetUsage {
                rx_bps: 5.0,
                ifaces: vec![IfaceUsage {
                    name: "en0".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            procs: Some(Arc::new(ProcTop::default())),
            ..Default::default()
        };
        let lean = s.lean();
        assert!(lean.per_cpu_pct.is_empty() && lean.net.ifaces.is_empty() && lean.procs.is_none());
        assert_eq!(lean.net.rx_bps, 5.0);

        let json = serde_json::to_value(&lean).unwrap();
        for absent in ["cpu_max", "ram_max", "per_cpu_pct", "procs", "legacy"] {
            assert!(json.get(absent).is_none(), "{absent} serialized");
        }
        assert!(json["net"].get("ifaces").is_none() && json["net"].get("rx_max").is_none());

        let full = serde_json::to_value(&s).unwrap();
        assert_eq!(full["per_cpu_pct"], serde_json::json!([1.0]));
        assert_eq!(full["procs"]["by_cpu"], serde_json::Value::Null);
    }
}
