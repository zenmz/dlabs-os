use crate::audit::AgentAuditLog;
use crate::policy::{ApprovalQueue, ApprovalTokens};
use crate::threads::AgentThreads;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepResult {
    pub expired_actions: usize,
    pub closed_threads: usize,
    pub pruned_audit_entries: usize,
}

/// Periodic background sweeper matching `App\AgentMesh\Sweeper\AgentMeshSweeper`.
pub struct AgentMeshSweeper {
    approval_queue: Arc<ApprovalQueue>,
    approval_tokens: Arc<ApprovalTokens>,
    threads: Arc<AgentThreads>,
    audit_log: Arc<AgentAuditLog>,
}

impl std::fmt::Debug for AgentMeshSweeper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentMeshSweeper").finish()
    }
}

impl AgentMeshSweeper {
    pub fn new(
        approval_queue: Arc<ApprovalQueue>,
        approval_tokens: Arc<ApprovalTokens>,
        threads: Arc<AgentThreads>,
        audit_log: Arc<AgentAuditLog>,
    ) -> Self {
        Self {
            approval_queue,
            approval_tokens,
            threads,
            audit_log,
        }
    }

    pub fn tick(&self, now: i64) -> SweepResult {
        let expired_actions = self.approval_queue.expire_waiting(now);
        let closed_threads = self.threads.close_expired(now);
        self.approval_tokens.prune(now);

        // Prune audit log entries older than 90 days
        let ninety_days_ago = now - (90 * 86400);
        let pruned_audit_entries = self.audit_log.prune(ninety_days_ago);

        SweepResult {
            expired_actions,
            closed_threads,
            pruned_audit_entries,
        }
    }
}
