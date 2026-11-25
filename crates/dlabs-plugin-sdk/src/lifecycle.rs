use std::fmt;
use std::sync::Arc;

pub type LifecycleHookFn = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;
pub type LifecycleUpgradeHookFn = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

#[derive(Default, Clone)]
pub struct LifecycleHooks {
    pub on_install: Option<LifecycleHookFn>,
    pub on_upgrade: Option<LifecycleUpgradeHookFn>,
    pub on_uninstall: Option<LifecycleHookFn>,
    pub on_boot: Option<LifecycleHookFn>,
}

impl fmt::Debug for LifecycleHooks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LifecycleHooks")
            .field("has_install", &self.on_install.is_some())
            .field("has_upgrade", &self.on_upgrade.is_some())
            .field("has_uninstall", &self.on_uninstall.is_some())
            .field("has_boot", &self.on_boot.is_some())
            .finish()
    }
}

impl LifecycleHooks {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn install(&self) -> Result<(), String> {
        if let Some(f) = &self.on_install {
            f()
        } else {
            Ok(())
        }
    }

    pub fn upgrade(&self, from_version: &str) -> Result<(), String> {
        if let Some(f) = &self.on_upgrade {
            f(from_version)
        } else {
            Ok(())
        }
    }

    pub fn uninstall(&self) -> Result<(), String> {
        if let Some(f) = &self.on_uninstall {
            f()
        } else {
            Ok(())
        }
    }

    pub fn boot(&self) -> Result<(), String> {
        if let Some(f) = &self.on_boot {
            f()
        } else {
            Ok(())
        }
    }
}
