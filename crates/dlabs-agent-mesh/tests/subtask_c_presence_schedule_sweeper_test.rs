#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_agent_mesh::audit::{AgentAuditLog, AuditEntry};
use dlabs_agent_mesh::policy::{ApprovalQueue, ApprovalTokens, QueuedAction};
use dlabs_agent_mesh::presence::{PresenceService, PresenceState};
use dlabs_agent_mesh::project_ref::ProjectRef;
use dlabs_agent_mesh::schedule::{ScheduleItem, ScheduleSources};
use dlabs_agent_mesh::sweeper::AgentMeshSweeper;
use dlabs_agent_mesh::threads::AgentThreads;
use serde_json::json;
use std::sync::Arc;

#[test]
fn test_presence_service_hierarchy_and_focus() {
    let presence = PresenceService::new();
    let now = 1700000000;

    // 1. Default presence is online
    assert_eq!(presence.current(now), PresenceState::Online);
    assert!(!presence.in_focus(now));

    // 2. Calendar block sets presence to focus
    presence.set_calendar_block(PresenceState::Focus, now + 3600);
    assert_eq!(presence.current(now), PresenceState::Focus);
    assert!(presence.in_focus(now));

    // 3. Manual presence overrides calendar block
    presence.set_manual(PresenceState::Busy, Some(now + 1800));
    assert_eq!(presence.current(now), PresenceState::Busy);
    assert!(!presence.in_focus(now));

    // After manual expires, falls back to calendar block
    assert_eq!(presence.current(now + 2000), PresenceState::Focus);

    // 4. Away lock signal overrides everything
    presence.set_away(true);
    assert_eq!(presence.current(now), PresenceState::Away);
    presence.set_away(false);

    // Clear manual
    presence.clear_manual();
    assert!(presence.manual(now).is_none());
}

#[test]
fn test_schedule_sources_registration_and_query() {
    let sources = ScheduleSources::new();

    sources.register(
        "core.tasks",
        "Core Tasks",
        Arc::new(|from, to| {
            vec![ScheduleItem {
                ref_id: "task-001".to_string(),
                title: format!("Deliver release between {from} and {to}"),
                all_day: true,
                starts_at: from.to_string(),
                ends_at: Some(to.to_string()),
                status: Some("todo".to_string()),
                open_intent: Some(json!({ "slug": "core.tasks", "args": { "id": 1 } })),
            }]
        }),
    );

    let list = sources.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "core.tasks");
    assert_eq!(list[0].label, "Core Tasks");

    let items = sources.items_from("core.tasks", "2026-11-24", "2026-11-25");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].ref_id, "task-001");
    assert!(items[0].title.contains("2026-11-24"));

    // Unknown source returns empty
    let empty = sources.items_from("unknown.source", "from", "to");
    assert!(empty.is_empty());
}

#[test]
fn test_agent_mesh_sweeper_tick() {
    let tokens = Arc::new(ApprovalTokens::new());
    let queue = Arc::new(ApprovalQueue::new(tokens.clone()));
    let threads = Arc::new(AgentThreads::new());
    let audit_log = Arc::new(AgentAuditLog::new());

    let sweeper = AgentMeshSweeper::new(
        queue.clone(),
        tokens.clone(),
        threads.clone(),
        audit_log.clone(),
    );

    let now = 1700000000;
    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let pref = ProjectRef::new("dproject", "sweep", ep).unwrap();

    // 1. Add queued action expiring at now + 50
    queue
        .queue(QueuedAction {
            sender: ep.to_string(),
            corr_id: "c-sweep-1".to_string(),
            thread_id: None,
            project_ref: pref.clone(),
            capability: "dproject.test".to_string(),
            args: json!({}),
            created_at: now,
            deadline_at: Some(now + 50),
            state: "pending".to_string(),
        })
        .unwrap();

    // 2. Add thread with max_wall_s = 60
    threads
        .open(
            "th-sweep",
            ep,
            "opener",
            pref,
            vec![],
            "Sweep thread",
            Some(10),
            Some(60),
            now,
        )
        .unwrap();

    // 3. Add old audit log entry (>90 days ago) without owner decision
    let old_time = now - (100 * 86400);
    audit_log
        .record(AuditEntry {
            id: None,
            time: old_time,
            sender: ep.to_string(),
            project_key: None,
            project_ref: None,
            thread_id: None,
            corr_id: None,
            kind: "ask".to_string(),
            capability: None,
            input: None,
            decision: "denied".to_string(),
            reason: Some("rate".to_string()),
            owner_decision: None,
            result: None,
            summary: None,
            tools: None,
            cost: None,
        })
        .unwrap();

    // Run tick at now + 100
    let res = sweeper.tick(now + 100);
    assert_eq!(res.expired_actions, 1);
    assert_eq!(res.closed_threads, 1);
    assert_eq!(res.pruned_audit_entries, 1);
}
