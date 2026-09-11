//! Catch-up CRDT-LWW generik (`MERGE_SYNC_ALPN`) — full-snapshot dua arah, buta domain.
//! Dipakai pipa `doc` saat peer online (`NeighborUp`).

use anyhow::{Context, Result};
use iroh::EndpointId;

use crate::doc::{get_or_load, merge_and_emit};
use crate::fabric::subscribed_as;
use crate::state::{Node, TopicMode};

pub(crate) const MERGE_SYNC_ALPN: &[u8] = b"dlabsos/p2p/merge-sync/0";
pub(crate) const MAX_SNAPSHOT: usize = 32 * 1024 * 1024;

/// Sisi client: kirim snapshot lokal, terima snapshot peer, merge balik + emit.
pub(crate) async fn sync_with_peer(node: &Node, topic: &str, peer: EndpointId) -> Result<()> {
    let local = {
        let mut map = node.docs.lock().await;
        get_or_load(&mut map, &node.docs_dir, topic)?.save_bytes()
    };

    let conn = node
        .endpoint
        .connect(peer, MERGE_SYNC_ALPN)
        .await
        .context("connect merge-sync")?;
    let (mut send, mut recv) = conn.open_bi().await.context("open_bi merge-sync")?;
    let _ = send.write_all(topic.as_bytes()).await;
    let _ = send.write_all(b"\n").await;
    let _ = send.write_all(&local).await;
    let _ = send.finish();

    let reply = recv
        .read_to_end(MAX_SNAPSHOT)
        .await
        .context("baca balasan merge-sync")?;
    if !reply.is_empty() {
        let tk = node.keys_for_topic(topic).await;
        merge_and_emit(node, topic, &reply, &tk).await?;
    }
    Ok(())
}

/// Sisi server: terima `{topic}\n{snapshot}`, merge, balas snapshot lokal terkini.
#[derive(Clone)]
pub(crate) struct MergeSyncProto {
    pub(crate) node: Node,
}

impl std::fmt::Debug for MergeSyncProto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MergeSyncProto").finish_non_exhaustive()
    }
}

impl iroh::protocol::ProtocolHandler for MergeSyncProto {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        while let Ok((mut send, mut recv)) = conn.accept_bi().await {
            let data = match recv.read_to_end(MAX_SNAPSHOT).await {
                Ok(d) => d,
                Err(_) => break,
            };
            let Some(nl) = data.iter().position(|b| *b == b'\n') else {
                continue;
            };
            let topic = String::from_utf8_lossy(&data[..nl]).to_string();
            let snapshot = &data[nl + 1..];

            // Gating anti-spoof: hanya merge topic yang SEDANG di-subscribe sbg MergeDoc.
            if !subscribed_as(&self.node, &topic, TopicMode::MergeDoc).await {
                continue;
            }
            // Peer ini berkepentingan pada doc ini — catat sbg sasaran dorongan terarah untuk
            // snapshot yang kelak tak muat di frame gossip (lihat `topic_members`).
            crate::fabric::remember_topic_members(
                &self.node,
                &topic,
                std::iter::once(conn.remote_id().to_string()),
            )
            .await;
            let tk = self.node.keys_for_topic(&topic).await;
            if merge_and_emit(&self.node, &topic, snapshot, &tk)
                .await
                .is_err()
            {
                continue;
            }

            let reply = {
                let mut map = self.node.docs.lock().await;
                match get_or_load(&mut map, &self.node.docs_dir, &topic) {
                    Ok(store) => store.save_bytes(),
                    Err(_) => continue,
                }
            };
            let _ = send.write_all(&reply).await;
            let _ = send.finish();
        }
        Ok(())
    }
}
