#![allow(clippy::module_inception, clippy::too_many_arguments)]

pub mod audit;
pub mod error;
pub mod policy;
pub mod presence;
pub mod project_ref;
pub mod refusal_reason;
pub mod registry;
pub mod roster;
pub mod routes;
pub mod schedule;
pub mod sweeper;
pub mod tasks;
pub mod threads;

pub use audit::{AgentAuditLog, AuditEntry};
pub use error::AgentMeshError;
pub use policy::{
    AgentPolicy, ApprovalQueue, ApprovalToken, ApprovalTokens, ContactOverrides, MeshRateLimits,
    PolicyDecision, PolicyRequest, PrivateProjects, QueuedAction, RepoBindingItem, RepoBindings,
};
pub use presence::{CalendarBlock, ManualPresence, PresenceService, PresenceState};
pub use project_ref::ProjectRef;
pub use refusal_reason::RefusalReason;
pub use registry::{
    AgentCard, AgentRegistry, AgentResult, Caller, Capability, CapabilityHandler, CapabilityMode,
    PeerCards,
};
pub use roster::{AgentRoster, ProjectRoster, PublishResult, ReceiveStatus, RosterMember};
pub use routes::{AgentMeshState, agent_mesh_router};
pub use schedule::{ScheduleItem, ScheduleSourceFn, ScheduleSourceInfo, ScheduleSources};
pub use sweeper::{AgentMeshSweeper, SweepResult};
pub use tasks::{
    AgentTaskInbox, AgentTaskOutbox, TaskAssignPayload, TaskInbox, TaskKind, TaskStatus,
};
pub use threads::{AgentThread, AgentThreads, ThreadState, ThreadTurn};
