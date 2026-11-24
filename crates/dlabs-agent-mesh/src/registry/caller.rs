use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};

/// Who asks: the node owner, or a peer for one project (and optionally one thread).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caller {
    pub peer: Option<String>,
    pub project: Option<ProjectRef>,
    pub thread_id: Option<String>,
}

impl Caller {
    pub fn owner() -> Self {
        Self {
            peer: None,
            project: None,
            thread_id: None,
        }
    }

    pub fn peer(
        endpoint_id: impl Into<String>,
        project: ProjectRef,
        thread_id: Option<String>,
    ) -> Self {
        Self {
            peer: Some(endpoint_id.into()),
            project: Some(project),
            thread_id,
        }
    }

    pub fn is_owner(&self) -> bool {
        self.peer.is_none()
    }
}
