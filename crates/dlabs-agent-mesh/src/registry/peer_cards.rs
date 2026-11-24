use super::card::AgentCard;
use crate::error::AgentMeshError;
use std::collections::HashMap;
use std::sync::RwLock;

/// Peer cards store matching `App\AgentMesh\Mesh\PeerCards`.
#[derive(Debug, Default)]
pub struct PeerCards {
    cards_by_peer: RwLock<HashMap<String, Vec<AgentCard>>>,
}

impl PeerCards {
    pub const MAX_AGENTS_PER_PEER: usize = 32;
    pub const MAX_CAPABILITIES_PER_PEER: usize = 64;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn store_card(&self, peer_endpoint: &str, card: AgentCard) -> Result<(), AgentMeshError> {
        let mut map = self
            .cards_by_peer
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        let list = map.entry(peer_endpoint.to_string()).or_default();

        // If card has empty capabilities, remove agent
        if card.capabilities.is_empty() {
            list.retain(|c| c.agent != card.agent);
            return Ok(());
        }

        // Replace or insert
        if let Some(pos) = list.iter().position(|c| c.agent == card.agent) {
            list[pos] = card;
        } else if list.len() < Self::MAX_AGENTS_PER_PEER {
            list.push(card);
        }

        Ok(())
    }

    pub fn get_cards(&self, peer_endpoint: &str) -> Vec<AgentCard> {
        self.cards_by_peer
            .read()
            .ok()
            .and_then(|m| m.get(peer_endpoint).cloned())
            .unwrap_or_default()
    }

    pub fn remove_peer(&self, peer_endpoint: &str) {
        if let Ok(mut map) = self.cards_by_peer.write() {
            map.remove(peer_endpoint);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut map) = self.cards_by_peer.write() {
            map.clear();
        }
    }
}
