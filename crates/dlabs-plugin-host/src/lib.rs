//! WebAssembly component plugin host for DLabsOS.
//!
//! Provides pooling allocator execution, disk caching, lifecycle and capabilities
//! management, and Axum HTTP route dispatch into guest components implementing
//! `wasi:http/incoming-handler`.

pub mod cache;
pub mod capabilities;
pub mod dispatch;
pub mod elevated;
pub mod engine;
pub mod error;
pub mod installer;
pub mod manager;
pub mod metrics;
pub mod package;
pub mod permissions;
pub mod router;
pub mod sdk;
pub mod state;

pub use cache::CompileCache;
pub use capabilities::add_capabilities_to_linker;
pub use engine::HostEngine;
pub use error::PluginHostError;
pub use installer::{
    CURRENT_KERNEL_VERSION, InstallOptions, InstallReport, PROTECTED_SLUGS, PackageArchive,
    PackageError, PackageInstaller, PermissionDiff, PermissionItem, UninstallReport,
    compare_version, slug_to_studly,
};
pub use manager::{ApiMessage, PluginHostManager};
pub use metrics::{PluginMetrics, PluginMetricsSnapshot};
pub use package::{PackageInstancePre, PackageLimits};
pub use permissions::{
    FileAccess, FileScopePermission, PackagePermissions, ProcessArgs, ProcessPermission,
};
pub use router::plugin_router;
pub use state::{PluginCtx, PluginHostServices};
