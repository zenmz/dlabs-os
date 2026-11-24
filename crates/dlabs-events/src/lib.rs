//! Typed in-process event bus for DLabs.

pub mod bus;
pub mod error;
pub mod events;

pub use bus::EventBus;
pub use error::EventsError;
pub use events::{
    AuthorityEventStored, CertRevoked, CustomEvent, Event, MailboxMessageReceived, PluginChanged,
    RawEvent, WindowLayoutUpdated,
};
