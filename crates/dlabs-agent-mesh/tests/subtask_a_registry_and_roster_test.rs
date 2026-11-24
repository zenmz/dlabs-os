#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_agent_mesh::project_ref::ProjectRef;
use dlabs_agent_mesh::registry::{
    AgentCard, AgentRegistry, Caller, Capability, CapabilityMode, PeerCards,
};
use dlabs_agent_mesh::roster::{ProjectRoster, ReceiveStatus, RosterMember};
use serde_json::json;
use std::sync::Arc;

#[test]
fn test_project_ref_validation_and_key() {
    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    // Valid ref
    let pref = ProjectRef::new("dproject", "proj-101", ep).unwrap();
    assert_eq!(pref.provider, "dproject");
    assert_eq!(pref.uid, "proj-101");
    assert_eq!(pref.creator, ep);

    let key = pref.key();
    assert_eq!(key.len(), 64);

    // Empty fields rejected
    assert!(ProjectRef::new("", "uid", ep).is_err());
    assert!(ProjectRef::new("provider", "", ep).is_err());

    // Invalid creator endpoint rejected
    assert!(ProjectRef::new("provider", "uid", "invalid-endpoint").is_err());

    // Control characters rejected
    assert!(ProjectRef::new("prov\nid", "uid", ep).is_err());
}

#[test]
fn test_capability_and_agent_card_validation() {
    // Valid capability
    let cap1 = Capability::new(
        "dproject.activity",
        CapabilityMode::Read,
        false,
        "Fetch member activity",
        json!({}),
    )
    .unwrap();
    assert_eq!(cap1.agent(), "dproject");
    assert_eq!(cap1.async_minutes(), 240);

    let cap2 = Capability::new(
        "dproject.create_task",
        CapabilityMode::Action,
        true,
        "Create task",
        json!({}),
    )
    .unwrap()
    .with_async_max_minutes(60)
    .unwrap()
    .with_owner_only(true);
    assert!(cap2.owner_only);

    // Invalid capability id rejected
    assert!(Capability::new("no_dot_name", CapabilityMode::Read, false, "Desc", json!({})).is_err());

    // Agent card requires capabilities to match agent
    let card = AgentCard::new("dproject", "DProject", vec![cap1.clone(), cap2.clone()]).unwrap();
    assert_eq!(card.agent, "dproject");

    let foreign_cap = Capability::new(
        "dcode.audit",
        CapabilityMode::Action,
        true,
        "Audit repo",
        json!({}),
    )
    .unwrap();
    assert!(AgentCard::new("dproject", "DProject", vec![foreign_cap]).is_err());

    // Announced card excludes owner_only
    let ann = card.announced();
    let caps = ann["capabilities"].as_array().unwrap();
    assert_eq!(caps.len(), 1);
    assert_eq!(caps[0]["id"], "dproject.activity");
}

#[test]
fn test_agent_registry_invoke_and_fingerprint() {
    let registry = AgentRegistry::new();

    let cap_read = Capability::new(
        "dproject.summary",
        CapabilityMode::Read,
        false,
        "Summary",
        json!({}),
    )
    .unwrap();

    let cap_owner = Capability::new(
        "dproject.admin_action",
        CapabilityMode::Action,
        false,
        "Admin",
        json!({}),
    )
    .unwrap()
    .with_owner_only(true);

    let card = AgentCard::new("dproject", "DProject", vec![cap_read, cap_owner]).unwrap();
    registry.register_card(card).unwrap();

    // Fingerprint is stable hex string
    let fp = registry.fingerprint();
    assert_eq!(fp.len(), 64);

    // Invoke known read capability
    let res = registry.invoke("dproject.summary", &json!({}), &Caller::owner(), Some("c-1"));
    assert_eq!(res.status, "answered");
    assert_eq!(res.corr_id, "c-1");

    // Invoke unknown capability
    let res_unk = registry.invoke("unknown.cap", &json!({}), &Caller::owner(), Some("c-2"));
    assert_eq!(res_unk.status, "unavailable");

    // Invoke owner_only capability as peer -> unavailable
    let ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let pref = ProjectRef::new("dproject", "p1", ep).unwrap();
    let peer_caller = Caller::peer(ep, pref, None);
    let res_peer = registry.invoke(
        "dproject.admin_action",
        &json!({}),
        &peer_caller,
        Some("c-3"),
    );
    assert_eq!(res_peer.status, "unavailable");

    // Register custom handler
    registry
        .register_handler(
            "dproject.summary",
            Arc::new(|_caller, args| {
                let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("anon");
                Ok(dlabs_agent_mesh::registry::AgentResult::answered(
                    "custom",
                    json!({ "greeting": format!("Hello, {name}") }),
                ))
            }),
        )
        .unwrap();

    let res_custom = registry.invoke(
        "dproject.summary",
        &json!({ "name": "Alice" }),
        &Caller::owner(),
        Some("c-4"),
    );
    assert_eq!(res_custom.status, "answered");
    assert_eq!(res_custom.result.unwrap()["greeting"], "Hello, Alice");
}

#[test]
fn test_peer_cards_store() {
    let peer_cards = PeerCards::new();
    let peer_ep = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    let cap = Capability::new("dspec.read", CapabilityMode::Read, false, "Read", json!({})).unwrap();
    let card = AgentCard::new("dspec", "DSpec", vec![cap]).unwrap();

    peer_cards.store_card(peer_ep, card).unwrap();
    assert_eq!(peer_cards.get_cards(peer_ep).len(), 1);

    // Empty capabilities removes agent
    let empty_card = AgentCard::new("dspec", "DSpec", vec![]).unwrap();
    peer_cards.store_card(peer_ep, empty_card).unwrap();
    assert!(peer_cards.get_cards(peer_ep).is_empty());
}

#[test]
fn test_project_roster_publish_and_receive() {
    let creator_ep = "1111111111111111111111111111111111111111111111111111111111111111";
    let member_ep = "2222222222222222222222222222222222222222222222222222222222222222";
    let other_ep = "3333333333333333333333333333333333333333333333333333333333333333";

    let roster_mgr = ProjectRoster::new(creator_ep);
    let project = ProjectRef::new("dproject", "alpha", creator_ep).unwrap();

    // Non-creator publishing fails
    let non_creator_mgr = ProjectRoster::new(member_ep);
    assert!(
        non_creator_mgr
            .publish(&project, "Title", None, vec![])
            .is_err()
    );

    // Creator publishes version 1
    let members = vec![
        RosterMember::new(member_ep, "Bob"),
        RosterMember::new(other_ep, "Charlie"),
    ];
    let pub_res = roster_mgr
        .publish(&project, "Alpha Project", Some("git@github.com:alpha/repo.git"), members)
        .unwrap();
    assert_eq!(pub_res.version, 1);
    assert_eq!(pub_res.sent_to.len(), 2);

    // Creator is always member
    assert!(roster_mgr.is_member(creator_ep, &project));
    assert!(roster_mgr.is_member(member_ep, &project));
    assert!(roster_mgr.is_member(other_ep, &project));
    assert_eq!(
        roster_mgr.repo_of(&project),
        Some("git@github.com:alpha/repo.git".to_string())
    );

    // Member receives roster from creator
    let payload = json!({
        "project_ref": project,
        "version": 1,
        "title": "Alpha Project",
        "repo_hint": "git@github.com:alpha/repo.git",
        "members": [
            { "endpoint_id": member_ep, "display_name": "Bob" },
            { "endpoint_id": other_ep, "display_name": "Charlie" }
        ]
    });

    // Receive on member node
    let status = non_creator_mgr.receive(creator_ep, &payload);
    assert_eq!(status, ReceiveStatus::Stored);
    assert!(non_creator_mgr.is_member(member_ep, &project));
    assert!(non_creator_mgr.is_member(creator_ep, &project));

    // Shared projects query
    let shared = non_creator_mgr.shared_projects(creator_ep);
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0], project);

    // Reject non-creator sender
    let status_fake = non_creator_mgr.receive("fake-sender-64chars0000000000000000000000000000000000000000000000", &payload);
    assert_eq!(status_fake, ReceiveStatus::NotCreator);

    // Reject stale version
    let status_stale = non_creator_mgr.receive(creator_ep, &payload);
    assert_eq!(status_stale, ReceiveStatus::Stale);
}
