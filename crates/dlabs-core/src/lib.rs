//! Core application orchestration and service coordination for DLabsOS.

pub mod error;
pub mod legacy_stack;

pub use error::CoreError;
pub use legacy_stack::{LegacyStack, SidecarProcess};
