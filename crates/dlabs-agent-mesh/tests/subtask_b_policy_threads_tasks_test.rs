#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_agent_mesh::audit::{AgentAuditLog, AuditEntry};
use dlabs_agent_mesh::policy::{
    AgentPolicy, ApprovalQueue, ApprovalTokens, ContactOverrides, PolicyDecision, PolicyRequest,
    PrivateProjects, QueuedAction, RepoBindings,
};
use dlabs_agent_mesh::project_ref::ProjectRef;
use dlabs_agent_mesh::refusal_reason::RefusalReason;
use dlabs_agent_mesh::registry::{AgentCard, AgentRegistry, Capability, CapabilityMode};
use dlabs_agent_mesh::roster::{ProjectRoster, RosterMember};
use dlabs_agent_mesh::tasks::{TaskAssignPayload, TaskInbox, TaskKind, TaskStatus};
use dlabs_agent_mesh::threads::{AgentThreads, ThreadState};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[test]
fn test_refusal_reasons_mapping() {
    let reasons = vec![
        RefusalReason::NotMember,
        RefusalReason::Blocked,
        RefusalReason::Private,
        RefusalReason::Focus,
        RefusalReason::Budget,
        RefusalReason::Rate,
        RefusalReason::PackageGate,
        RefusalReason::RepoMismatch,
        RefusalReason::RepoUnlinked,
        RefusalReason::OwnerRejected,
        RefusalReason::Expired,
        RefusalReason::HandoverRefused,
    ];

    for r in reasons {
        let s = r.as_str();
        assert_eq!(RefusalReason::from_str_lossy(s), Some(r));
    }
}

#[test]
fn test_overrides_private_and_repo_bindings() {
    let overrides = ContactOverrides::new();
    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    assert!(!overrides.is_blocked(ep));
    overrides.deny(ep);
    assert!(overrides.is_blocked(ep));
    overrides.clear(ep);
    assert!(!overrides.is_blocked(ep));

    let privates = PrivateProjects::new();
    let pref = ProjectRef::new("dproject", "secret", ep).unwrap();
    assert!(!privates.is_private(&pref));
    privates.set(&pref, true);
    assert!(privates.is_private(&pref));
    privates.set(&pref, false);
    assert!(!privates.is_private(&pref));

    let repos = RepoBindings::new();
    assert!(repos.bound(&pref).is_none());
    repos.confirm(&pref, "/path/to/repo");
    assert_eq!(repos.bound(&pref), Some("/path/to/repo".to_string()));
    repos.unbind(&pref);
    assert!(repos.bound(&pref).is_none());
}

#[test]
fn test_approval_queue_and_tokens() {
    let tokens = Arc::new(ApprovalTokens::new());
    let queue = ApprovalQueue::new(tokens.clone());

    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let pref = ProjectRef::new("dproject", "ops", ep).unwrap();

    let now = 1700000000;
    let item = QueuedAction {
        sender: ep.to_string(),
        corr_id: "corr-100".to_string(),
        thread_id: None,
        project_ref: pref.clone(),
        capability: "dproject.create_task".to_string(),
        args: json!({ "title": "Deploy v2" }),
        created_at: now,
        deadline_at: Some(now + 3600),
        state: "pending".to_string(),
    };

    queue.queue(item).unwrap();
    assert_eq!(queue.pending().len(), 1);

    // Approve
    let token_id = queue.approve(ep, "corr-100", now).unwrap();
    assert!(queue.pending().is_empty());

    // Verify token
    let verified = tokens.verify_and_consume(&token_id, now).unwrap();
    assert_eq!(verified.sender, ep);
    assert_eq!(verified.corr_id, "corr-100");

    // Second consume fails (single-use)
    assert!(tokens.verify_and_consume(&token_id, now).is_none());

    // Reject flow
    let item2 = QueuedAction {
        sender: ep.to_string(),
        corr_id: "corr-101".to_string(),
        thread_id: None,
        project_ref: pref,
        capability: "dproject.create_task".to_string(),
        args: json!({}),
        created_at: now,
        deadline_at: Some(now + 100),
        state: "pending".to_string(),
    };
    queue.queue(item2).unwrap();
    queue.reject(ep, "corr-101").unwrap();
    assert!(queue.pending().is_empty());

    // Expiry
    let item3 = QueuedAction {
        sender: ep.to_string(),
        corr_id: "corr-102".to_string(),
        thread_id: None,
        project_ref: ProjectRef::new("dproject", "exp", ep).unwrap(),
        capability: "dproject.exp".to_string(),
        args: json!({}),
        created_at: now,
        deadline_at: Some(now + 50),
        state: "pending".to_string(),
    };
    queue.queue(item3).unwrap();
    assert_eq!(queue.expire_waiting(now + 60), 1);
}

#[test]
fn test_agent_policy_decisions() {
    let self_ep = "1111111111111111111111111111111111111111111111111111111111111111";
    let member_ep = "2222222222222222222222222222222222222222222222222222222222222222";
    let stranger_ep = "3333333333333333333333333333333333333333333333333333333333333333";

    let roster = Arc::new(ProjectRoster::new(self_ep));
    let overrides = Arc::new(ContactOverrides::new());
    let private = Arc::new(PrivateProjects::new());
    let repo_bindings = Arc::new(RepoBindings::new());
    let registry = Arc::new(AgentRegistry::new());

    let policy = AgentPolicy::new(
        roster.clone(),
        overrides.clone(),
        private.clone(),
        repo_bindings.clone(),
        registry.clone(),
    );

    let pref = ProjectRef::new("dproject", "main", self_ep).unwrap();
    roster
        .publish(
            &pref,
            "Main Project",
            None,
            vec![RosterMember::new(member_ep, "Member")],
        )
        .unwrap();

    let cap_read = Capability::new(
        "dproject.read_summary",
        CapabilityMode::Read,
        false,
        "Read summary",
        json!({}),
    )
    .unwrap();

    let cap_action = Capability::new(
        "dproject.do_action",
        CapabilityMode::Action,
        false,
        "Do action",
        json!({}),
    )
    .unwrap();

    let cap_presence = Capability::new(
        "core.presence",
        CapabilityMode::Read,
        false,
        "Presence",
        json!({}),
    )
    .unwrap();

    registry
        .register_card(
            AgentCard::new(
                "dproject",
                "DProject",
                vec![cap_read.clone(), cap_action.clone()],
            )
            .unwrap(),
        )
        .unwrap();
    registry
        .register_card(AgentCard::new("core", "Core", vec![cap_presence]).unwrap())
        .unwrap();

    let now = 1700000000;

    // 1. Stranger rejected as not_member
    let req_stranger = PolicyRequest {
        sender: stranger_ep.to_string(),
        project: pref.clone(),
        capability_id: "dproject.read_summary".to_string(),
        kind: "ask".to_string(),
        args: json!({}),
        thread_id: None,
    };
    assert_eq!(
        policy.decide(&req_stranger, now),
        PolicyDecision::Refuse(RefusalReason::NotMember)
    );

    // 2. Member read allowed
    let req_read = PolicyRequest {
        sender: member_ep.to_string(),
        project: pref.clone(),
        capability_id: "dproject.read_summary".to_string(),
        kind: "ask".to_string(),
        args: json!({}),
        thread_id: None,
    };
    assert!(policy.decide(&req_read, now).is_allowed());

    // 3. Member action queued
    let req_action = PolicyRequest {
        sender: member_ep.to_string(),
        project: pref.clone(),
        capability_id: "dproject.do_action".to_string(),
        kind: "action".to_string(),
        args: json!({}),
        thread_id: None,
    };
    assert!(policy.decide(&req_action, now).is_queued());

    // 4. Focus active blocks read, but core.presence is exempt
    policy.set_focus(true);
    assert_eq!(
        policy.decide(&req_read, now),
        PolicyDecision::Refuse(RefusalReason::Focus)
    );

    let req_presence = PolicyRequest {
        sender: member_ep.to_string(),
        project: pref.clone(),
        capability_id: "core.presence".to_string(),
        kind: "ask".to_string(),
        args: json!({}),
        thread_id: None,
    };
    assert!(policy.decide(&req_presence, now).is_allowed());
    policy.set_focus(false);

    // 5. Private project blocks read/action, core.presence is exempt
    private.set(&pref, true);
    assert_eq!(
        policy.decide(&req_read, now),
        PolicyDecision::Refuse(RefusalReason::Private)
    );
    assert!(policy.decide(&req_presence, now).is_allowed());
    private.set(&pref, false);

    // 6. Blocked contact override (advance time past minute window)
    let now = now + 100;
    overrides.deny(member_ep);
    assert_eq!(
        policy.decide(&req_read, now),
        PolicyDecision::Refuse(RefusalReason::Blocked)
    );
    overrides.clear(member_ep);

    // 7. Rate limit: after 6 requests in 1 minute -> rate
    let now = now + 100;
    for _ in 0..6 {
        assert!(policy.preflight(member_ep, now).is_none());
    }
    assert_eq!(
        policy.preflight(member_ep, now),
        Some(RefusalReason::Rate)
    );
}

#[test]
fn test_agent_threads_lifecycle() {
    let threads = AgentThreads::new();
    let opener_ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let pref = ProjectRef::new("dproject", "thread-proj", opener_ep).unwrap();

    let now = 1700000000;
    let thread = threads
        .open(
            "th-100",
            opener_ep,
            "opener",
            pref,
            vec!["peer-ep".to_string()],
            "Feature discussion",
            Some(3),
            Some(3600),
            now,
        )
        .unwrap();

    assert_eq!(thread.id, 1);
    assert_eq!(thread.state, ThreadState::Live.as_str());

    // Record turn 1
    let turn1 = threads
        .record_turn(1, 1, opener_ep, "dcode.query", "What is the status?", None, now)
        .unwrap();
    assert_eq!(turn1.turn, 1);

    // Pending action moves thread to waiting
    threads.inc_pending_actions(1);
    assert_eq!(threads.get(1).unwrap().state, ThreadState::Waiting.as_str());

    threads.dec_pending_actions(1);
    assert_eq!(threads.get(1).unwrap().state, ThreadState::Live.as_str());

    // Record turn 2 and 3 (max_turns = 3)
    threads
        .record_turn(1, 2, "peer-ep", "dcode.query", "Next turn", None, now + 10)
        .unwrap();
    threads
        .record_turn(1, 3, opener_ep, "dcode.query", "Final turn", None, now + 20)
        .unwrap();

    // Max turns reached closes thread
    let closed = threads.get(1).unwrap();
    assert_eq!(closed.state, ThreadState::Closed.as_str());
    assert_eq!(closed.close_reason, Some("max_turns".to_string()));

    // Turns after closure fail
    assert!(
        threads
            .record_turn(1, 4, opener_ep, "dcode.query", "After close", None, now + 30)
            .is_err()
    );
}

#[test]
fn test_task_inbox_lifecycle_and_handovers() {
    let inbox = TaskInbox::new();
    let creator_ep = "1111111111111111111111111111111111111111111111111111111111111111";
    let sender_ep = "2222222222222222222222222222222222222222222222222222222222222222";
    let third_ep = "3333333333333333333333333333333333333333333333333333333333333333";

    let pref = ProjectRef::new("dproject", "task-proj", creator_ep).unwrap();
    let now = 1700000000;

    // Outbox assign
    let outbox_task = inbox
        .assign("assignee-ep", &pref, "task-ref-1", TaskKind::Code, "Build feature", now)
        .unwrap();
    assert_eq!(outbox_task.id, 1);
    assert_eq!(inbox.list_outbox().len(), 1);

    // Inbound assign
    let payload = TaskAssignPayload {
        task_ref: "task-ref-1".to_string(),
        kind: TaskKind::Code,
        title: "Build feature".to_string(),
        description: Some("Implement backend".to_string()),
        due: Some(now + 86400),
        project_ref: pref.clone(),
        repo_hint: None,
        assigned_by: sender_ep.to_string(),
        assigned_by_name: Some("Bob".to_string()),
    };

    let inbound_task = inbox.receive_assign(payload, now).unwrap();
    assert_eq!(inbound_task.id, 1);
    assert_eq!(inbound_task.state, "review");

    // Accept task
    assert!(inbox.accept(1, now));
    assert_eq!(inbox.list_inbox()[0].state, "accepted");

    // Report status
    assert!(inbox.report_status(1, TaskStatus::InProgress, now + 100));

    // Non-creator handover attempt from third party -> pending_handover
    let handover_payload = TaskAssignPayload {
        task_ref: "task-ref-1".to_string(),
        kind: TaskKind::Code,
        title: "Build feature updated".to_string(),
        description: None,
        due: None,
        project_ref: pref.clone(),
        repo_hint: None,
        assigned_by: third_ep.to_string(),
        assigned_by_name: Some("Charlie".to_string()),
    };
    let pending_task = inbox.receive_assign(handover_payload, now + 200).unwrap();
    assert_eq!(pending_task.state, "pending_handover");

    // Owner confirms handover
    assert!(inbox.decide_handover(1, true, now + 250));
    assert_eq!(inbox.list_inbox()[0].state, "review");

    // Creator handover is applied directly
    let creator_payload = TaskAssignPayload {
        task_ref: "task-ref-1".to_string(),
        kind: TaskKind::Code,
        title: "Creator reclaimed".to_string(),
        description: None,
        due: None,
        project_ref: pref,
        repo_hint: None,
        assigned_by: creator_ep.to_string(),
        assigned_by_name: Some("Admin".to_string()),
    };
    let creator_task = inbox.receive_assign(creator_payload, now + 300).unwrap();
    assert_eq!(creator_task.assigner, creator_ep);
    assert_eq!(creator_task.state, "review");
}

#[test]
fn test_agent_audit_log_record_complete_and_prune() {
    let log = AgentAuditLog::new();
    let now = 1700000000;

    let entry = AuditEntry {
        id: None,
        time: now,
        sender: "ep-peer".to_string(),
        project_key: Some("key-1".to_string()),
        project_ref: None,
        thread_id: None,
        corr_id: Some("corr-99".to_string()),
        kind: "ask".to_string(),
        capability: Some("dproject.summary".to_string()),
        input: Some("summary request".to_string()),
        decision: "allowed".to_string(),
        reason: None,
        owner_decision: None,
        result: None,
        summary: None,
        tools: None,
        cost: None,
    };

    let recorded = log.record(entry).unwrap();
    assert_eq!(recorded.id, Some(1));

    // Complete audit entry with result & cost
    log.complete(
        "ep-peer",
        "corr-99",
        Some("approved"),
        Some(json!({ "summary": "done" })),
        Some("Completed summary"),
        Some(vec!["tool_a".to_string()]),
        Some(0.005),
    );

    let mut filter = HashMap::new();
    filter.insert("sender".to_string(), "ep-peer".to_string());
    let recent = log.recent(filter, 10);
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].owner_decision, Some("approved".to_string()));
    assert_eq!(recent[0].cost, Some(0.005));

    // Prune entries older than threshold (entries with owner_decision are preserved)
    let pruned = log.prune(now + 100);
    assert_eq!(pruned, 0); // preserved because owner_decision is some
}
