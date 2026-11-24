//! Core WebAssembly plugin host runtime for DLabsOS.
//!
//! Provides Wasmtime pooling allocator engine, compilation cache, per-package
//! `InstancePre`, epoch-based cancellation, and Axum dispatch to guest
//! `wasi:http/incoming-handler`.

pub mod cache;
pub mod engine;
pub mod error;
pub mod manager;
pub mod metrics;
pub mod package;
pub mod router;
pub mod state;

pub use cache::CompileCache;
pub use engine::HostEngine;
pub use error::PluginHostError;
pub use manager::PluginHostManager;
pub use metrics::{PluginMetrics, PluginMetricsSnapshot};
pub use package::{PackageInstancePre, PackageLimits};
pub use router::plugin_router;
pub use state::PluginCtx;
