//! Process supervisor and child process lifecycle manager.

pub mod backoff;
pub mod crashloop;
pub mod error;
pub mod health;
pub mod limits;
pub mod log;
pub mod process;

pub use backoff::BackoffPolicy;
pub use crashloop::CrashLoopPolicy;
pub use error::SupervisorError;
pub use health::HealthCheck;
pub use limits::raise_file_limit;
pub use log::{LogConfig, rotate_if_needed};
pub use process::{ChildProcess, ProcessSpec};
