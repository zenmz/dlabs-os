//! DLabsOS kernel P2P library.
//! Domain-blind generic fabric: mailbox 1:1, topic pubsub, doc CRDT-LWW, feed append-only, stream tunnel, and blobs.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::too_many_arguments,
    clippy::manual_flatten,
    clippy::collapsible_if,
    clippy::large_enum_variant,
    clippy::type_complexity
)]

pub mod blob;
pub mod blob_store;
pub mod boot;
pub mod ca;
pub mod cli;
pub mod contacts;
pub mod crypto;
pub mod custody;
pub mod diagnostics;
pub mod doc;
pub mod fabric;
pub mod feed;
pub mod liveness;
pub mod local_names;
pub mod mailbox;
pub mod merge_sync;
pub mod pins;
pub mod sentinel;
pub mod settings;
pub mod signal;
pub mod state;
pub mod stream;
pub mod tasks;
pub mod trust;
pub mod util;

pub use boot::{P2pHandle, P2pNode};
pub use cli::{MailboxListenerFn, MailboxRouterFn, P2pConfig};
pub use mailbox::MailboxIncoming;
pub use state::Node;
