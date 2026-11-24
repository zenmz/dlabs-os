//! Core metrics data models, serialization, and duration utilities.

use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;

/// Host metrics snapshot at a point in time. Matches the Go metricsd JSON schema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sample {
    /// Unix timestamp in seconds.
    pub ts: i64,
    /// Total CPU utilization percentage (0.00 - 100.00).
    pub cpu_pct: f64,
    /// Per-core utilization percentage (index = core number).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_cpu_pct: Option<Vec<f64>>,
    /// RAM usage.
    pub ram: Usage,
    /// Swap memory usage.
    pub swap: Usage,
    /// Disk usage for monitored filesystem mountpoint.
    pub disk: Usage,
}

/// Resource usage in bytes and percentage.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Usage {
    pub used: u64,
    pub total: u64,
    pub pct: f64,
}

/// Static host hardware metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostInfo {
    pub model: String,
    pub cores: usize,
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

/// Parses Go-style duration strings (e.g., "1s", "15s", "1m", "5m", "1h", "24h", "168h", "7d").
pub fn parse_duration(s: &str) -> Result<Duration, DurationParseError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(DurationParseError::Empty);
    }

    let mut total_secs: u64 = 0;
    let mut num_buf = String::new();

    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_ascii_digit() {
            num_buf.push(ch);
        } else {
            if num_buf.is_empty() {
                return Err(DurationParseError::InvalidFormat(s.to_string()));
            }

            let num: u64 = num_buf
                .parse()
                .map_err(|_| DurationParseError::InvalidFormat(s.to_string()))?;
            num_buf.clear();

            let unit = match ch {
                's' => 1,
                'm' => {
                    // Check if followed by 's' (i.e. 'ms')
                    if chars.peek() == Some(&'s') {
                        chars.next();
                        // Round up fractional seconds or minimum 1 if > 0
                        if num > 0 {
                            1
                        } else {
                            0
                        }
                    } else {
                        60
                    }
                }
                'h' => 3600,
                'd' => 86400,
                _ => return Err(DurationParseError::InvalidFormat(s.to_string())),
            };

            total_secs = total_secs
                .checked_add(num.saturating_mul(unit))
                .ok_or_else(|| DurationParseError::InvalidFormat(s.to_string()))?;
        }
    }

    if !num_buf.is_empty() {
        // Trailing number with no unit
        return Err(DurationParseError::InvalidFormat(s.to_string()));
    }

    Ok(Duration::from_secs(total_secs))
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
    fn test_parse_duration() {
        assert_eq!(parse_duration("1s").unwrap(), Duration::from_secs(1));
        assert_eq!(parse_duration("15s").unwrap(), Duration::from_secs(15));
        assert_eq!(parse_duration("1m").unwrap(), Duration::from_secs(60));
        assert_eq!(parse_duration("5m").unwrap(), Duration::from_secs(300));
        assert_eq!(parse_duration("1h").unwrap(), Duration::from_secs(3600));
        assert_eq!(parse_duration("24h").unwrap(), Duration::from_secs(86400));
        assert_eq!(parse_duration("7d").unwrap(), Duration::from_secs(7 * 86400));
        assert_eq!(parse_duration("168h").unwrap(), Duration::from_secs(168 * 3600));
        assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(5400));

        assert!(parse_duration("").is_err());
        assert!(parse_duration("abc").is_err());
        assert!(parse_duration("10").is_err());
    }
}
