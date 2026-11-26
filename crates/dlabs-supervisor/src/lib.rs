//! Process supervisor, manifest discovery, and child process lifecycle manager.

pub mod api;
pub mod backoff;
pub mod crashloop;
pub mod discovery;
pub mod error;
pub mod health;
pub mod limits;
pub mod log;
pub mod memory;
pub mod process;
pub mod runner;
pub mod unit;
pub mod watcher;

pub use api::{load_or_create_runner_token, start_supervisor_server, SupervisorConfig, SupervisorHandle};
pub use backoff::BackoffPolicy;
pub use crashloop::CrashLoopPolicy;
pub use discovery::{scan_manifests, DiscoveryResult};
pub use error::SupervisorError;
pub use health::HealthCheck;
pub use limits::raise_file_limit;
pub use log::{rotate_if_needed, LogConfig};
pub use memory::MemoryJudge;
pub use process::{ChildProcess, ProcessSpec};
pub use runner::SupervisorManager;
pub use unit::{from_manifest, Origin, RestartPolicy, RunResult, Unit, UnitKind, UnitSummary};
pub use watcher::{build_unit, UnitStatus, Watcher};
