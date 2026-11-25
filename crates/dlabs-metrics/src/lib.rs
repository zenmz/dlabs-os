//! Embedded and standalone host metrics daemon service.
//!
//! Provides sysinfo-based host resource monitoring (CPU, RAM, Swap, Disk) with an
//! in-memory ring buffer, SQLite historical persistence with downsampling, and
//! real-time SSE streaming.

pub mod collector;
pub mod config;
pub mod server;
pub mod store;
pub mod types;

pub use collector::{Collector, SubscriberGuard};
pub use config::MetricsConfig;
pub use server::{HistoryQuery, MetricsHandle, MetricsServer, MetricsServerError};
pub use store::{MetricsStore, StoreError};
pub use types::{parse_duration, round2, DurationParseError, HostInfo, Sample, Usage};
