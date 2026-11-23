//! HTTP server assembly, middleware, and route dispatch for DLabsOS.

pub mod health;
pub mod router;
pub mod server;

pub use health::{CoreHealth, LegacyHealth, UpResponse, check_health};
pub use router::{AppState, create_app};
pub use server::run_server;
