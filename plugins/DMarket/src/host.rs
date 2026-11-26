//! Facts about the receiving host: kernel version and package platform vocabulary.

use dlabs_plugin_sdk::capabilities::packages;
use serde_json::Value;

pub const PLATFORM_ANY: &str = "any";
pub const PLATFORM_MACOS: &str = "macos";
pub const PLATFORM_WINDOWS: &str = "windows";
pub const PLATFORM_LINUX: &str = "linux";

/// What the node reports about itself (`packages.node-capabilities`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostInfo {
    pub kernel_version: String,
    pub platform: String,
}

impl HostInfo {
    pub fn current() -> Result<Self, String> {
        let caps = packages::node_capabilities()?;
        let field = |key: &str| caps.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let kernel_version = field("kernel_version");
        if kernel_version.is_empty() {
            return Err("node capabilities report no kernel_version".to_string());
        }
        Ok(Self { kernel_version, platform: platform_from_os(&field("platform")).to_string() })
    }
}

/// `PackagePlatform::current()`: Darwin -> macos, Windows -> windows, anything else -> linux.
pub fn platform_from_os(os: &str) -> &'static str {
    match os {
        "macos" | "darwin" | "Darwin" => PLATFORM_MACOS,
        "windows" | "Windows" => PLATFORM_WINDOWS,
        _ => PLATFORM_LINUX,
    }
}

/// `version_compare()` over dotted numeric versions.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect() };
    let (pa, pb) = (parts(a), parts(b));
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let ord = pa.get(i).copied().unwrap_or(0).cmp(&pb.get(i).copied().unwrap_or(0));
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    std::cmp::Ordering::Equal
}
