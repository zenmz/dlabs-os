//! Port layout for core services, daemons, and external sidecars.

use crate::profile::Profile;
use serde::{Deserialize, Serialize};

/// All network ports utilized across DLabsOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortLayout {
    /// Rust core HTTP gateway (5758, dev: 15758).
    pub core: u16,
    /// Supervised legacy Laravel backend (5760, dev: 15760).
    pub legacy: u16,
    /// Realtime broadcast WebSocket / Reverb (8081, dev: 18081).
    pub realtime: u16,
    /// P2P mesh daemon / p2pd (3040, dev: 13040).
    pub p2p: u16,
    /// Metrics daemon / metricsd (3030, dev: 13030).
    pub metrics: u16,
    /// Terminal PTY daemon / termd (3031, dev: 13031).
    pub pty: u16,
    /// Process runner daemon / drunnerd (3034, dev: 13034).
    pub runner: u16,
    /// AI Chat daemon / aichatd (3037, dev: 13037).
    pub ai_chat: u16,
    /// Code server sidecar (3050, dev: 13050).
    pub code_server: u16,
}

impl PortLayout {
    /// Port offset added to all services when running under Dev profile.
    pub const DEV_OFFSET: u16 = 10000;

    /// Generates default ports appropriate for the given profile.
    pub fn for_profile(profile: Profile) -> Self {
        let offset = if profile.is_dev() {
            Self::DEV_OFFSET
        } else {
            0
        };
        Self {
            core: 5758 + offset,
            legacy: 5760 + offset,
            realtime: 8081 + offset,
            p2p: 3040 + offset,
            metrics: 3030 + offset,
            pty: 3031 + offset,
            runner: 3034 + offset,
            ai_chat: 3037 + offset,
            code_server: 3050 + offset,
        }
    }
}
