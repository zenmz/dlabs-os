//! Core application orchestration and service coordination for DLabsOS.

pub mod error;
pub mod legacy_stack;
pub mod p2p;

pub use error::CoreError;
pub use legacy_stack::{LegacyStack, SidecarProcess};
pub use p2p::start_p2p_node;
