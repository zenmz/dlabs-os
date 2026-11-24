//! Core application orchestration and service coordination for DLabsOS.

pub mod error;
pub mod legacy_stack;
pub mod mailbox_bridge;
pub mod metrics;
pub mod p2p;
pub mod pty;
pub mod supervisor;

pub use error::CoreError;
pub use legacy_stack::{LegacyStack, SidecarProcess};
pub use mailbox_bridge::MailboxBridge;
pub use metrics::start_metrics_service;
pub use p2p::start_p2p_node;
pub use pty::start_pty_service;
pub use supervisor::start_supervisor_service;
pub use dlabs_pty::{PtyConfig, PtyHandle};
pub use dlabs_supervisor::{SupervisorConfig, SupervisorHandle};
