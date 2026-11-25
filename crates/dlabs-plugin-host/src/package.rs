use serde::{Deserialize, Serialize};
use std::sync::Arc;
use wasmtime::component::Component;
use wasmtime_wasi_http::p2::bindings::ProxyPre;

pub use crate::capabilities::bindings::{Package, PackagePre};
use crate::metrics::PluginMetrics;
use crate::permissions::PackagePermissions;
use crate::state::PluginCtx;

/// Resource limits configured for a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageLimits {
    /// Maximum memory allowed in megabytes (default 256 MB, up to 1024 MB).
    pub memory_mb: u32,
    /// HTTP request timeout in seconds (default 30 seconds).
    pub http_timeout_s: u64,
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self {
            memory_mb: 256,
            http_timeout_s: 30,
        }
    }
}

impl PackageLimits {
    /// Calculate the number of epoch ticks (100ms each) for the configured HTTP timeout.
    pub fn http_epoch_deadline_ticks(&self) -> u64 {
        // 1 second = 10 ticks (100ms per tick)
        self.http_timeout_s.saturating_mul(10).max(1)
    }
}

/// Pre-instantiated plugin package ready for fast concurrent instantiation.
pub struct PackageInstancePre {
    pub slug: String,
    pub version: String,
    pub limits: PackageLimits,
    pub permissions: Arc<PackagePermissions>,
    pub metrics: Arc<PluginMetrics>,
    pub component: Component,
    pub pre: ProxyPre<PluginCtx>,
    pub package_pre: PackagePre<PluginCtx>,
    pub db_pool: Option<sqlx::SqlitePool>,
}

impl std::fmt::Debug for PackageInstancePre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PackageInstancePre")
            .field("slug", &self.slug)
            .field("version", &self.version)
            .field("limits", &self.limits)
            .field("permissions", &self.permissions)
            .finish_non_exhaustive()
    }
}
