//! Port layout for core services, daemons, and external sidecars.

use crate::error::ConfigError;
use crate::profile::Profile;
use serde::{Deserialize, Serialize};

/// All network ports utilized across DLabsOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortLayout {
    /// Rust core HTTP gateway (5758, dev: 15758).
    pub core: u16,
    /// Realtime Pusher-protocol WebSocket, former Reverb (8081, dev: 18081).
    pub realtime: u16,
    /// Embedded P2P node HTTP/SSE API (3040, dev: 13040).
    pub p2p: u16,
    /// Metrics service (3030, dev: 13030).
    pub metrics: u16,
    /// Terminal PTY service (3031, dev: 13031).
    pub pty: u16,
    /// Process runner API (3034, dev: 13034).
    pub runner: u16,
    /// Agent runtime (3037, dev: 13037).
    pub ai_chat: u16,
    /// Code server sidecar (3050, dev: 13050).
    pub code_server: u16,
    /// Legacy Laravel sidecar (5760, dev: 15760).
    pub legacy: u16,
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
    /// Shifts a single port by `offset`, failing when the result leaves 1..=65535.
    pub fn shift(port: u16, offset: i32) -> Result<u16, ConfigError> {
        let shifted = i32::from(port) + offset;
        u16::try_from(shifted)
            .ok()
            .filter(|p| *p != 0)
            .ok_or_else(|| ConfigError::InvalidPort {
                var: "DLABS_PORT_OFFSET".to_string(),
                value: format!("{port}{offset:+}"),
            })
    }

    /// Returns this layout with every port shifted by `offset`.
    pub fn offset_by(self, offset: i32) -> Result<Self, ConfigError> {
        Ok(Self {
            core: Self::shift(self.core, offset)?,
            legacy: Self::shift(self.legacy, offset)?,
            realtime: Self::shift(self.realtime, offset)?,
            p2p: Self::shift(self.p2p, offset)?,
            metrics: Self::shift(self.metrics, offset)?,
            pty: Self::shift(self.pty, offset)?,
            runner: Self::shift(self.runner, offset)?,
            ai_chat: Self::shift(self.ai_chat, offset)?,
            code_server: Self::shift(self.code_server, offset)?,
        })
    }
}
