//! Workspace domain modules (activities, tasks, workflows, artifacts, system).

pub mod activities;
pub mod artifacts;
pub mod system;
pub mod tasks;
pub mod workflow_relay;
pub mod workflows;

/// Formats the current UTC timestamp as ISO-8601 with fractional microseconds (`YYYY-MM-DDTHH:MM:SS.ffffffZ`).
/// Uses Howard Hinnant's Euclidean affine date algorithm to stay 100% dependency-free and advisory-clean.
pub fn iso_now() -> String {
    let now = std::time::SystemTime::now();
    let duration = now
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();
    let subsec_micros = duration.subsec_micros();
    let days = (secs / 86400) as i64;
    let rem_secs = secs % 86400;
    let hh = rem_secs / 3600;
    let mm = (rem_secs % 3600) / 60;
    let ss = rem_secs % 60;

    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{subsec_micros:06}Z")
}
