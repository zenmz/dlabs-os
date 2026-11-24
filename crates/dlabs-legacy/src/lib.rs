//! Strangler reverse proxy and legacy backend adapter.

pub mod error;
pub mod forwarder;
pub mod ownership;

pub use error::LegacyError;
pub use forwarder::LegacyForwarder;
pub use ownership::{
    MailboxRule, ModuleDefinition, ModuleResolution, ModuleState, OwnershipMap, RouteRule,
};
