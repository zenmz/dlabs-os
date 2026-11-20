//! p2pd — DLabsOS P2P kernel (iroh); domain-blind, knows transport pipes only.
//! Docs: docs/00-reference/50-workspace/70-p2p/README.md.

mod blob;
mod blob_store;
mod boot;
mod ca;
mod cli;
mod contacts;
mod crypto;
mod custody;
mod diagnostics;
mod doc;
mod fabric;
mod feed;
mod liveness;
mod local_names;
mod mailbox;
mod merge_sync;
mod pins;
mod sentinel;
mod settings;
mod signal;
mod state;
mod stream;
mod tasks;
mod trust;
mod util;

fn main() -> anyhow::Result<()> {
    boot::main()
}
