//! p2pd — DLabsOS kernel P2P (iroh). Buta-domain: kernel hanya tahu bentuk pipa
//! transport (mailbox/topic/doc/feed/stream), bukan arti payload. Peta API & aturan batas:
//! docs/00-reference/50-workspace/70-p2p/ (mulai dari README.md; kontrak route &
//! peta modul di 10-transport-api.md).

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
