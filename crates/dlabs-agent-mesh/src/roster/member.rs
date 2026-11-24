use serde::{Deserialize, Serialize};

pub const DISPLAY_NAME_MAX: usize = 120;

/// Member of a project roster matching `App\AgentMesh\Models\AgentRoster`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterMember {
    pub endpoint_id: String,
    pub display_name: String,
}

impl RosterMember {
    pub fn new(endpoint_id: impl Into<String>, display_name: impl Into<String>) -> Self {
        let mut display_name = display_name.into();
        if display_name.len() > DISPLAY_NAME_MAX {
            display_name.truncate(DISPLAY_NAME_MAX);
        }
        Self {
            endpoint_id: endpoint_id.into(),
            display_name,
        }
    }
}
