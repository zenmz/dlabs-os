#[derive(Debug, Clone, Copy)]
pub struct PackageRepoGuard;

impl PackageRepoGuard {
    pub const PROTECTED_SLUGS: [&'static str; 3] = ["dsystem", "ai-chat", "metrics"];

    pub fn is_protected(slug: &str) -> bool {
        Self::PROTECTED_SLUGS.contains(&slug)
    }

    pub fn validate_uninstall(slug: &str) -> Result<(), String> {
        if Self::is_protected(slug) {
            Err(format!(
                "Package '{slug}' is a core system component and cannot be uninstalled."
            ))
        } else {
            Ok(())
        }
    }
}
