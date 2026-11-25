//! Configuration loading and runtime path resolution for DLabsOS.

pub mod config;
pub mod error;
pub mod ports;
pub mod profile;

pub use config::{Config, LegacyConfig};
pub use error::ConfigError;
pub use ports::PortLayout;
pub use profile::Profile;
