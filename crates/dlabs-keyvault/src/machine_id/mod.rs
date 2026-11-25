use crate::error::KeyVaultError;
use std::fmt::Debug;

pub trait MachineIdAdapter: Debug + Send + Sync {
    /// Platform namespace used as normalization prefix, e.g. "darwin"/"windows"/"linux".
    fn platform_namespace(&self) -> &str;

    /// Raw machine-id from this OS.
    fn current(&self) -> Result<String, KeyVaultError>;
}

/// Fixed mock adapter for testing
#[derive(Debug, Clone)]
pub struct MockMachineId {
    pub namespace: String,
    pub id: String,
}

impl MockMachineId {
    pub fn new(namespace: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            id: id.into(),
        }
    }
}

impl MachineIdAdapter for MockMachineId {
    fn platform_namespace(&self) -> &str {
        &self.namespace
    }

    fn current(&self) -> Result<String, KeyVaultError> {
        Ok(self.id.clone())
    }
}

pub mod macos;
pub mod linux;
pub mod windows;

pub use linux::LinuxMachineId;
pub use macos::MacOsMachineId;
pub use windows::WindowsMachineId;

/// MachineId resolver matching `App\KeyVault\MachineId\MachineIdResolver`.
pub struct MachineIdResolver;

impl MachineIdResolver {
    pub fn detect() -> Box<dyn MachineIdAdapter> {
        if let (Ok(ns), Ok(id)) = (
            std::env::var("DLABS_PLATFORM_NS"),
            std::env::var("DLABS_MACHINE_ID"),
        ) {
            return Box::new(MockMachineId::new(ns, id));
        }
        #[cfg(target_os = "macos")]
        {
            Box::new(MacOsMachineId)
        }
        #[cfg(target_os = "windows")]
        {
            Box::new(WindowsMachineId)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Box::new(LinuxMachineId::default())
        }
    }

    /// Normalized id: `platform_namespace:lowercase(trim(machine_id))`, matching PHP.
    pub fn normalized_id(adapter: &dyn MachineIdAdapter) -> Result<String, KeyVaultError> {
        let raw = adapter.current()?;
        let trimmed = raw.trim().to_lowercase();
        Ok(format!("{}:{}", adapter.platform_namespace(), trimmed))
    }
}
