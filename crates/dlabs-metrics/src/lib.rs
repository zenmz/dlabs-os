//! Embedded and standalone host metrics daemon service.
//!
//! Samples CPU (total + per core), RAM, swap, disk, network throughput and, while a detail
//! subscriber is connected, the top processes. Keeps an in-memory ring buffer, persists
//! per-window averages and peaks plus threshold events to SQLite, and streams over SSE.

pub mod ai_usage;
pub mod battery;
pub mod collector;
pub mod config;
pub mod net;
pub mod procs;
pub mod recorder;
pub mod server;
pub mod store;
pub mod types;

pub use collector::{Collector, Frame, SubscriberGuard};
pub use config::MetricsConfig;
pub use recorder::{Bucket, Evaluator, Metric, Recorder, Rule};
pub use server::{HistoryQuery, MetricsHandle, MetricsServer, MetricsServerError};
pub use store::{MetricsStore, StoreError};
pub use types::{
    history_step, parse_duration, parse_range, round2, DurationParseError, Event, HostInfo,
    IfaceUsage, NetUsage, ProcInfo, ProcTop, Sample, Usage, MAX_BUCKETS,
};
