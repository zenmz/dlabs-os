//! p2pd — DLabsOS standalone P2P daemon.

fn main() -> anyhow::Result<()> {
    dlabs_p2p::P2pNode::run_cli()
}
