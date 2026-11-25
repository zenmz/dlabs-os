use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Per-package runtime metrics for monitoring, diagnostics, and health inspection.
#[derive(Debug, Default)]
pub struct PluginMetrics {
    pub requests_total: AtomicU64,
    pub requests_active: AtomicU64,
    pub requests_failed: AtomicU64,
    pub traps_total: AtomicU64,
    pub timeouts_total: AtomicU64,
    pub latency_ms_total: AtomicU64,
}

impl PluginMetrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_start(&self) {
        self.requests_total.fetch_add(1, Ordering::Relaxed);
        self.requests_active.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_success(&self, duration: Duration) {
        self.requests_active.fetch_sub(1, Ordering::Relaxed);
        self.latency_ms_total
            .fetch_add(duration.as_millis() as u64, Ordering::Relaxed);
    }

    pub fn record_failure(&self, duration: Duration) {
        self.requests_active.fetch_sub(1, Ordering::Relaxed);
        self.requests_failed.fetch_add(1, Ordering::Relaxed);
        self.latency_ms_total
            .fetch_add(duration.as_millis() as u64, Ordering::Relaxed);
    }

    pub fn record_trap(&self) {
        self.traps_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_timeout(&self) {
        self.timeouts_total.fetch_add(1, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> PluginMetricsSnapshot {
        PluginMetricsSnapshot {
            requests_total: self.requests_total.load(Ordering::Relaxed),
            requests_active: self.requests_active.load(Ordering::Relaxed),
            requests_failed: self.requests_failed.load(Ordering::Relaxed),
            traps_total: self.traps_total.load(Ordering::Relaxed),
            timeouts_total: self.timeouts_total.load(Ordering::Relaxed),
            latency_ms_total: self.latency_ms_total.load(Ordering::Relaxed),
        }
    }
}

/// Serializable point-in-time snapshot of plugin metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMetricsSnapshot {
    pub requests_total: u64,
    pub requests_active: u64,
    pub requests_failed: u64,
    pub traps_total: u64,
    pub timeouts_total: u64,
    pub latency_ms_total: u64,
}
