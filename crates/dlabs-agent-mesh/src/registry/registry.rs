use super::capability::Capability;
use super::card::AgentCard;
use super::caller::Caller;
use super::result::AgentResult;
use crate::error::AgentMeshError;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub type CapabilityHandler =
    Arc<dyn Fn(&Caller, &Value) -> Result<AgentResult, AgentMeshError> + Send + Sync>;

/// Central agent registry matching `App\AgentMesh\Registry\AgentRegistry`.
#[derive(Default)]
pub struct AgentRegistry {
    cards: RwLock<HashMap<String, AgentCard>>,
    handlers: RwLock<HashMap<String, CapabilityHandler>>,
}

impl std::fmt::Debug for AgentRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRegistry")
            .field("cards", &self.cards)
            .finish()
    }
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_card(&self, card: AgentCard) -> Result<(), AgentMeshError> {
        let mut cards = self
            .cards
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        cards.insert(card.agent.clone(), card);
        Ok(())
    }

    pub fn register_handler(
        &self,
        capability_id: impl Into<String>,
        handler: CapabilityHandler,
    ) -> Result<(), AgentMeshError> {
        let mut handlers = self
            .handlers
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        handlers.insert(capability_id.into(), handler);
        Ok(())
    }

    pub fn capability(&self, id: &str) -> Option<Capability> {
        let cards = self.cards.read().ok()?;
        for card in cards.values() {
            for cap in &card.capabilities {
                if cap.id == id {
                    return Some(cap.clone());
                }
            }
        }
        None
    }

    pub fn card(&self, agent: &str) -> Option<AgentCard> {
        self.cards.read().ok()?.get(agent).cloned()
    }

    pub fn all_cards(&self) -> Vec<AgentCard> {
        self.cards
            .read()
            .map(|c| c.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn fingerprint(&self) -> String {
        let cards = match self.cards.read() {
            Ok(c) => c,
            Err(_) => return String::new(),
        };
        let mut agents: Vec<&AgentCard> = cards.values().collect();
        agents.sort_by_key(|a| &a.agent);

        let announced: Vec<Value> = agents.iter().map(|a| a.announced()).collect();
        let json_bytes = serde_json::to_vec(&announced).unwrap_or_default();
        let mut hasher = Sha256::new();
        hasher.update(&json_bytes);
        hex::encode(hasher.finalize())
    }

    pub fn invoke(
        &self,
        capability_id: &str,
        args: &Value,
        caller: &Caller,
        corr_id: Option<&str>,
    ) -> AgentResult {
        let cid = corr_id.unwrap_or("auto-corr-id").to_string();

        let cap = match self.capability(capability_id) {
            Some(c) => c,
            None => return AgentResult::unavailable(&cid),
        };

        if cap.owner_only && !caller.is_owner() {
            return AgentResult::unavailable(&cid);
        }

        let handlers = match self.handlers.read() {
            Ok(h) => h,
            Err(_) => return AgentResult::failed(&cid, None),
        };

        if let Some(handler) = handlers.get(capability_id) {
            match handler(caller, args) {
                Ok(mut res) => {
                    res.corr_id = cid;
                    res
                }
                Err(_) => AgentResult::failed(&cid, None),
            }
        } else {
            // Default response when no handler registered
            match cap.mode {
                super::capability::CapabilityMode::Read => {
                    AgentResult::answered(&cid, serde_json::json!({ "status": "ok" }))
                }
                super::capability::CapabilityMode::Action => {
                    AgentResult::done(&cid, Some(serde_json::json!({ "status": "done" })))
                }
            }
        }
    }
}
