//! Configuration loading and runtime path resolution for DLabsOS.

pub mod config;
pub mod error;
pub mod package_roots;
pub mod ports;
pub mod profile;

pub use config::{Config, RealtimeKeys, Secrets};
pub use error::ConfigError;
pub use package_roots::{PACKAGE_KINDS, PackageRoots};
pub use ports::PortLayout;
pub use profile::Profile;
