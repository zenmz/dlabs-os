use super::capability::Capability;
use crate::error::AgentMeshError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Agent card matching `App\AgentMesh\Registry\AgentCard`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentCard {
    pub agent: String,
    pub label: String,
    pub capabilities: Vec<Capability>,
}

impl AgentCard {
    pub fn new(
        agent: impl Into<String>,
        label: impl Into<String>,
        capabilities: Vec<Capability>,
    ) -> Result<Self, AgentMeshError> {
        let agent = agent.into();
        if agent.is_empty()
            || !agent
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(AgentMeshError::InvalidCapability(format!(
                "Agent slug is invalid: {agent}"
            )));
        }

        for cap in &capabilities {
            if cap.agent() != agent {
                return Err(AgentMeshError::InvalidCapability(format!(
                    "Capability {} does not belong to agent {agent}",
                    cap.id
                )));
            }
        }

        Ok(Self {
            agent,
            label: label.into(),
            capabilities,
        })
    }

    pub fn announced(&self) -> Value {
        let caps: Vec<Value> = self
            .capabilities
            .iter()
            .filter(|c| !c.owner_only)
            .map(|c| c.announced())
            .collect();

        json!({
            "agent": self.agent,
            "capabilities": caps,
        })
    }
}
