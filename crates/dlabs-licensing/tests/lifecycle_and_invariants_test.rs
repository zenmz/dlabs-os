#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_arguments)]

use dlabs_licensing::cert::{
    OperationalSignerCert, ReleaseSignerCert, ResellerCert, RootKey, RootPolicy, RootRotation,
    SignatureEntry,
};
use dlabs_licensing::governance::{CascadeRevoke, MODE_ALL, QuotaTopup};
use dlabs_licensing::license::{
    ACTION_ISSUE, ACTION_MIGRATE, ACTION_RENEW, ACTION_REVOKE, ChainEntry, Entitlement,
    EntitlementState, IssuerEvent, KIND_LIFETIME, KIND_SUBSCRIPTION, LicenseFold, LicensePayload,
    TYPE_ISSUE, TYPE_MIGRATE, TYPE_RENEW, TYPE_REVOKE,
};
use dlabs_licensing::runtime::{
    LicenseFreshness, LicenseService, TrialRecord, TrialService, TrialState,
};
use dlabs_licensing::store::{CertResolver, DecodedEvent, ResolvedCert, WireCodec};
use dlabs_licensing::verifier::{ChainVerifier, ForkDetector, QuotaVerifier};
use dlabs_licensing::{Canonical, ProductScope, SignedStruct, domain_separation};

fn seed_hex(n: u64) -> String {
    format!("{:0>64x}", n)
}

fn keypair(n: u64) -> (String, String) {
    let (pk, _) = Canonical::keypair_from_seed(&seed_hex(n)).unwrap();
    (seed_hex(n), pk)
}

fn make_payload(
    payload_type: &str,
    license_id: &str,
    kind: &str,
    node_pubkey: Option<&str>,
    effective_expiry: Option<i64>,
    replaces: Option<&str>,
    issued_at: i64,
    reason_code: Option<&str>,
    salt_char: char,
) -> LicensePayload {
    LicensePayload {
        network_id: domain_separation::NETWORK_ID.to_string(),
        payload_type: payload_type.to_string(),
        commitment_salt: salt_char.to_string().repeat(32),
        license_id: license_id.to_string(),
        product_id: "plugin:dnote".to_string(),
        kind: kind.to_string(),
        node_pubkey: node_pubkey.map(|s| s.to_string()),
        issued_at,
        effective_expiry,
        terms_hash: "c".repeat(64),
        replaces_commitment: replaces.map(|s| s.to_string()),
        order_ref_hash: None,
        reason_code: reason_code.map(|s| s.to_string()),
        schema_version: domain_separation::SCHEMA_VERSION,
    }
}

fn make_event(
    sequence: i64,
    action: &str,
    commitment: &str,
    prev_hash: Option<&str>,
    replaces: Option<&str>,
    issue_counter: i64,
    signer_seed_n: u64,
) -> IssuerEvent {
    let (seed, pubkey) = keypair(signer_seed_n);
    let mut event = IssuerEvent {
        network_id: domain_separation::NETWORK_ID.to_string(),
        event_id: format!("ev-{}-{}", sequence, action),
        issuer_pubkey: pubkey,
        issuer_cert_id: "cert-op-1".to_string(),
        sequence,
        prev_event_hash: prev_hash.map(|s| s.to_string()),
        issue_counter,
        action: action.to_string(),
        license_commitment: commitment.to_string(),
        replaces_commitment: replaces.map(|s| s.to_string()),
        issued_at: 2000,
        authorization_refs: vec![],
        signature: None,
        schema_version: i64::from(domain_separation::SCHEMA_VERSION),
    };
    let sig = event.sign_with(&seed).unwrap();
    event.signature = Some(sig);
    event
}

// -----------------------------------------------------------------------------
// Invariant 1: Trust and Signatures
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_1_m_of_n_root_threshold_and_domain_separation() {
    let root_seeds = [1, 2, 3];
    let root_keys = root_seeds
        .iter()
        .map(|n| RootKey {
            key_id: format!("r{}", n),
            pubkey: keypair(*n).1,
        })
        .collect();

    let policy = RootPolicy {
        network_id: domain_separation::NETWORK_ID.to_string(),
        epoch: 1,
        root_keys,
        threshold: 2,
        valid_from: 1000,
        valid_until: None,
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let bytes = policy.signing_bytes().unwrap();

    // 2-of-3 with valid signatures from r1, r2 -> PASS
    let sigs_2 = vec![
        SignatureEntry {
            key_id: "r1".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(1)).unwrap(),
        },
        SignatureEntry {
            key_id: "r2".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(2)).unwrap(),
        },
    ];
    assert!(policy.verify_threshold_signatures(&sigs_2, &bytes));

    // Below threshold (1 sig) -> FAIL
    let sigs_1 = vec![SignatureEntry {
        key_id: "r1".to_string(),
        signature: Canonical::sign(&bytes, &seed_hex(1)).unwrap(),
    }];
    assert!(!policy.verify_threshold_signatures(&sigs_1, &bytes));

    // Duplicate key_id not counted twice -> FAIL
    let sigs_dup = vec![
        SignatureEntry {
            key_id: "r1".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(1)).unwrap(),
        },
        SignatureEntry {
            key_id: "r1".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(1)).unwrap(),
        },
    ];
    assert!(!policy.verify_threshold_signatures(&sigs_dup, &bytes));

    // Signature from outside key_id -> FAIL
    let sigs_outsider = vec![
        SignatureEntry {
            key_id: "r1".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(1)).unwrap(),
        },
        SignatureEntry {
            key_id: "outsider".to_string(),
            signature: Canonical::sign(&bytes, &seed_hex(99)).unwrap(),
        },
    ];
    assert!(!policy.verify_threshold_signatures(&sigs_outsider, &bytes));

    // Fail-open guard: 0 threshold rejected
    let mut zero_thresh_policy = policy.clone();
    zero_thresh_policy.threshold = 0;
    assert!(!zero_thresh_policy.verify_threshold_signatures(&[], &bytes));
}

#[test]
fn test_invariant_1_root_rotation_requires_dual_threshold() {
    let old_policy = RootPolicy {
        network_id: domain_separation::NETWORK_ID.to_string(),
        epoch: 1,
        root_keys: vec![
            RootKey {
                key_id: "r1".to_string(),
                pubkey: keypair(1).1,
            },
            RootKey {
                key_id: "r2".to_string(),
                pubkey: keypair(2).1,
            },
        ],
        threshold: 2,
        valid_from: 1000,
        valid_until: Some(2000),
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let new_policy = RootPolicy {
        network_id: domain_separation::NETWORK_ID.to_string(),
        epoch: 2,
        root_keys: vec![
            RootKey {
                key_id: "r3".to_string(),
                pubkey: keypair(3).1,
            },
            RootKey {
                key_id: "r4".to_string(),
                pubkey: keypair(4).1,
            },
        ],
        threshold: 2,
        valid_from: 2000,
        valid_until: None,
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let mut rotation = RootRotation {
        network_id: domain_separation::NETWORK_ID.to_string(),
        old_policy_hash: old_policy.content_hash().unwrap(),
        new_policy: new_policy.clone(),
        old_root_signatures: vec![],
        new_root_signatures: vec![],
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let rot_bytes = rotation.signing_bytes().unwrap();
    rotation.old_root_signatures = vec![
        SignatureEntry {
            key_id: "r1".to_string(),
            signature: Canonical::sign(&rot_bytes, &seed_hex(1)).unwrap(),
        },
        SignatureEntry {
            key_id: "r2".to_string(),
            signature: Canonical::sign(&rot_bytes, &seed_hex(2)).unwrap(),
        },
    ];
    rotation.new_root_signatures = vec![
        SignatureEntry {
            key_id: "r3".to_string(),
            signature: Canonical::sign(&rot_bytes, &seed_hex(3)).unwrap(),
        },
        SignatureEntry {
            key_id: "r4".to_string(),
            signature: Canonical::sign(&rot_bytes, &seed_hex(4)).unwrap(),
        },
    ];

    assert!(ChainVerifier::verify_root_rotation(&old_policy, &rotation));
}

// -----------------------------------------------------------------------------
// Invariant 2: Device Binding and Entitlement
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_2_device_binding_lifetime_and_subscription_expiry() {
    let (_, node_a) = keypair(90);
    let (_, node_b) = keypair(91);

    // Lifetime
    let payload_life = make_payload(
        TYPE_ISSUE,
        "lic-life",
        KIND_LIFETIME,
        Some(&node_a),
        None,
        None,
        2000,
        None,
        'a',
    );
    let event_life = make_event(
        1,
        ACTION_ISSUE,
        &payload_life.commitment().unwrap(),
        None,
        None,
        1,
        10,
    );
    let fold_life = LicenseFold::fold(
        &[ChainEntry {
            event: event_life,
            payload: Some(payload_life),
        }],
        999_999_999,
        &[],
    );
    assert!(fold_life.is_active());
    assert!(fold_life.is_valid_for_node(&node_a));
    assert!(!fold_life.is_valid_for_node(&node_b));

    // Subscription
    let payload_sub = make_payload(
        TYPE_ISSUE,
        "lic-sub",
        KIND_SUBSCRIPTION,
        Some(&node_a),
        Some(3000),
        None,
        2000,
        None,
        'b',
    );
    let event_sub = make_event(
        1,
        ACTION_ISSUE,
        &payload_sub.commitment().unwrap(),
        None,
        None,
        1,
        10,
    );
    let chain_sub = vec![ChainEntry {
        event: event_sub,
        payload: Some(payload_sub),
    }];

    // Active before expiry (now = 2500 < 3000)
    let fold_sub_active = LicenseFold::fold(&chain_sub, 2500, &[]);
    assert!(fold_sub_active.is_active());

    // Expired after expiry (now = 3001 > 3000)
    let fold_sub_expired = LicenseFold::fold(&chain_sub, 3001, &[]);
    assert_eq!(fold_sub_expired.state, EntitlementState::Expired);
    assert!(!fold_sub_expired.is_active());
}

#[test]
fn test_invariant_2_migration_atomically_switches_node_binding() {
    let (_, node_a) = keypair(90);
    let (_, node_b) = keypair(91);

    let issue_payload = make_payload(
        TYPE_ISSUE,
        "lic-mig",
        KIND_LIFETIME,
        Some(&node_a),
        None,
        None,
        2000,
        None,
        'a',
    );
    let issue_comm = issue_payload.commitment().unwrap();
    let issue_event = make_event(1, ACTION_ISSUE, &issue_comm, None, None, 1, 10);
    let issue_hash = issue_event.event_hash().unwrap();

    let mig_payload = make_payload(
        TYPE_MIGRATE,
        "lic-mig",
        KIND_LIFETIME,
        Some(&node_b),
        None,
        Some(&issue_comm),
        2500,
        None,
        'b',
    );
    let mig_comm = mig_payload.commitment().unwrap();
    let mig_event = make_event(
        2,
        ACTION_MIGRATE,
        &mig_comm,
        Some(&issue_hash),
        Some(&issue_comm),
        1,
        10,
    );

    let chain = vec![
        ChainEntry {
            event: issue_event,
            payload: Some(issue_payload),
        },
        ChainEntry {
            event: mig_event,
            payload: Some(mig_payload),
        },
    ];

    let fold = LicenseFold::fold(&chain, 3000, &[]);
    assert!(fold.is_active());
    assert_eq!(fold.node_pubkey.as_deref(), Some(node_b.as_str()));
    assert!(fold.is_valid_for_node(&node_b));
    assert!(!fold.is_valid_for_node(&node_a));
}

// -----------------------------------------------------------------------------
// Invariant 3: Ledger and Canonicality / Fork Detector
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_3_deterministic_hashing_and_fork_detection() {
    let genesis = make_event(1, ACTION_ISSUE, "comm-1", None, None, 1, 10);
    let gen_hash = genesis.event_hash().unwrap();

    // Two different children from the same parent sequence (fork)
    let child_a = make_event(2, ACTION_RENEW, "comm-2a", Some(&gen_hash), Some("comm-1"), 1, 10);
    let child_b = make_event(2, ACTION_RENEW, "comm-2b", Some(&gen_hash), Some("comm-1"), 1, 10);

    let forks = ForkDetector::detect_issuer_forks(&[genesis, child_a.clone(), child_b.clone()]);
    assert!(!forks.is_empty());
    assert!(ForkDetector::has_fork(&forks));

    // Competing successors without privileged revoke yield quarantine in LicenseFold
    let issue_payload = make_payload(
        TYPE_ISSUE,
        "lic-fork",
        KIND_LIFETIME,
        Some("node"),
        None,
        None,
        2000,
        None,
        'a',
    );
    let issue_comm = issue_payload.commitment().unwrap();
    let issue_event = make_event(1, ACTION_ISSUE, &issue_comm, None, None, 1, 10);

    let renew_a = make_payload(
        TYPE_RENEW,
        "lic-fork",
        KIND_LIFETIME,
        Some("node"),
        None,
        Some(&issue_comm),
        2500,
        None,
        'b',
    );
    let ev_a = make_event(
        2,
        ACTION_RENEW,
        &renew_a.commitment().unwrap(),
        Some(&issue_event.event_hash().unwrap()),
        Some(&issue_comm),
        1,
        10,
    );

    let renew_b = make_payload(
        TYPE_RENEW,
        "lic-fork",
        KIND_LIFETIME,
        Some("node"),
        None,
        Some(&issue_comm),
        2500,
        None,
        'c',
    );
    let ev_b = make_event(
        2,
        ACTION_RENEW,
        &renew_b.commitment().unwrap(),
        Some(&issue_event.event_hash().unwrap()),
        Some(&issue_comm),
        1,
        10,
    );

    let chain = vec![
        ChainEntry {
            event: issue_event,
            payload: Some(issue_payload),
        },
        ChainEntry {
            event: ev_a,
            payload: Some(renew_a),
        },
        ChainEntry {
            event: ev_b,
            payload: Some(renew_b),
        },
    ];

    let fold = LicenseFold::fold(&chain, 5000, &[]);
    assert_eq!(fold.state, EntitlementState::Quarantined);
    assert_eq!(fold.reason_code.as_deref(), Some("license-level-fork"));
}

// -----------------------------------------------------------------------------
// Invariant 4: Reseller Quota
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_4_reseller_quota_enforcement_and_topup() {
    let cert = ResellerCert {
        network_id: domain_separation::NETWORK_ID.to_string(),
        cert_id: "reseller-cert-1".to_string(),
        reseller_pubkey: keypair(20).1,
        display_name_hash: None,
        product_scope: vec!["plugin:*".to_string()],
        allowed_kinds: vec!["lifetime".to_string(), "subscription".to_string()],
        max_subscription_days: Some(365),
        base_quota: 2,
        reseller_agreement_hash: "a".repeat(64),
        not_before: 1000,
        not_after: 999999999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let mut event = make_event(2, ACTION_ISSUE, "comm", None, None, 2, 20);
    // Issue counter 2 on quota 2 -> valid
    assert!(QuotaVerifier::is_issue_counter_transition_valid(1, &event, 2));

    // Issue counter 3 on quota 2 -> invalid (exceeds quota)
    event.issue_counter = 3;
    assert!(!QuotaVerifier::is_issue_counter_transition_valid(2, &event, 2));

    // Topup increases effective quota; idempotent on duplicate topup_id
    let topup = QuotaTopup {
        topup_id: "topup-1".to_string(),
        reseller_cert_id: "reseller-cert-1".to_string(),
        additional_quota: 5,
        issued_at: 2000,
        reason_code: "prepaid".to_string(),
    };
    let topups = vec![topup.clone(), topup];
    assert_eq!(QuotaVerifier::effective_quota(&cert, &topups), 7);
}

// -----------------------------------------------------------------------------
// Invariant 5: Revocation and Cascade
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_5_individual_and_cascade_revocation() {
    let issue_payload = make_payload(
        TYPE_ISSUE,
        "lic-rev",
        KIND_LIFETIME,
        Some("nodeA"),
        None,
        None,
        2000,
        None,
        'a',
    );
    let issue_comm = issue_payload.commitment().unwrap();
    let issue_event = make_event(1, ACTION_ISSUE, &issue_comm, None, None, 1, 10);

    let revoke_payload = make_payload(
        TYPE_REVOKE,
        "lic-rev",
        KIND_LIFETIME,
        Some("nodeA"),
        None,
        Some(&issue_comm),
        2500,
        Some("terms-violation"),
        'b',
    );
    let rev_comm = revoke_payload.commitment().unwrap();
    let rev_event = make_event(
        2,
        ACTION_REVOKE,
        &rev_comm,
        Some(&issue_event.event_hash().unwrap()),
        Some(&issue_comm),
        1,
        10,
    );

    let fold = LicenseFold::fold(
        &[
            ChainEntry {
                event: issue_event,
                payload: Some(issue_payload),
            },
            ChainEntry {
                event: rev_event,
                payload: Some(revoke_payload),
            },
        ],
        3000,
        &[],
    );

    assert_eq!(fold.state, EntitlementState::Revoked);
    assert_eq!(fold.reason_code.as_deref(), Some("terms-violation"));
    assert!(!fold.is_active());

    // Cascade revoke
    let cascade = CascadeRevoke {
        reseller_cert_id: "cert-op-1".to_string(),
        mode: MODE_ALL.to_string(),
        from_issue_counter: None,
        product_scope: Some(vec!["plugin:*".to_string()]),
        effective_at: 2000,
        reason_code: "reseller-fraud".to_string(),
    };

    let active_payload = make_payload(
        TYPE_ISSUE,
        "lic-active",
        KIND_LIFETIME,
        Some("nodeA"),
        None,
        None,
        2000,
        None,
        'a',
    );
    let active_event = make_event(
        1,
        ACTION_ISSUE,
        &active_payload.commitment().unwrap(),
        None,
        None,
        1,
        10,
    );

    let fold_cascaded = LicenseFold::fold(
        &[ChainEntry {
            event: active_event,
            payload: Some(active_payload),
        }],
        3000,
        &[cascade],
    );

    assert_eq!(fold_cascaded.state, EntitlementState::Revoked);
    assert_eq!(fold_cascaded.reason_code.as_deref(), Some("cascade-revoke"));
}

// -----------------------------------------------------------------------------
// Invariant 6 & 7: Privacy and Key Separation
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_6_and_7_privacy_and_strict_key_separation() {
    let mut resolver = CertResolver::new();

    let op_cert = OperationalSignerCert {
        network_id: domain_separation::NETWORK_ID.to_string(),
        cert_id: "op-cert-1".to_string(),
        holder_pubkey: keypair(10).1,
        capabilities: vec!["license.issue".to_string()],
        product_scope: vec!["*".to_string()],
        quota: None,
        not_before: 1000,
        not_after: 999999999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    let release_cert = ReleaseSignerCert {
        network_id: domain_separation::NETWORK_ID.to_string(),
        cert_id: "rel-cert-1".to_string(),
        holder_pubkey: keypair(30).1,
        product_scope: vec!["*".to_string()],
        not_before: 1000,
        not_after: 999999999,
        root_epoch: 1,
        root_signatures: vec![],
        schema_version: domain_separation::SCHEMA_VERSION,
    };

    resolver.register_operational(op_cert);
    resolver.register_release_signer(release_cert);

    // Strict role separation: license resolution NEVER returns release signer cert
    let resolved = resolver.resolve("op-cert-1");
    assert!(matches!(resolved, Some(ResolvedCert::Operational(_))));

    let resolved_rel = resolver.resolve("rel-cert-1");
    assert_eq!(resolved_rel, None); // Release cert blocked on license path!

    // Release signer only resolved via dedicated method
    let resolved_rel_explicit = resolver.resolve_release_signer("rel-cert-1");
    assert!(resolved_rel_explicit.is_some());
}

// -----------------------------------------------------------------------------
// Invariant 8: Runtime Enforcement and Trial Policy
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_8_runtime_enforcement_fail_closed_and_trial_policy() {
    let trial_service = TrialService::new("test-machine-id".to_string())
        .with_trial_days("plugin:dnote", 14);
    let service = LicenseService::new(trial_service);

    // Absent license -> not allowed
    let decision = service.decide("plugin:dnote", None, None, false);
    assert!(!decision.allowed);
    assert_eq!(decision.status, "absent");

    // Active entitlement
    let active_ent = Entitlement::active(
        "lic-1".to_string(),
        "plugin:dnote".to_string(),
        KIND_LIFETIME.to_string(),
        Some("node1".to_string()),
        None,
    );
    let decision_active = service.decide("plugin:dnote", Some(&active_ent), None, false);
    assert!(decision_active.allowed);
    assert_eq!(decision_active.status, "active");

    // Revoked fails closed
    let revoked_ent = Entitlement::revoked(
        "lic-1".to_string(),
        "plugin:dnote".to_string(),
        Some("fraud".to_string()),
    );
    let decision_revoked = service.decide("plugin:dnote", Some(&revoked_ent), None, false);
    assert!(!decision_revoked.allowed);
    assert_eq!(decision_revoked.status, "revoked");

    // Trial evaluation with valid HMAC
    let mut record = TrialRecord {
        product_id: "plugin:dnote".to_string(),
        node_pubkey: Some("node1".to_string()),
        started_at: 1000,
        expires_at: 5000,
        last_seen_wall_clock: 2000,
        mac: String::new(),
    };
    record.mac = service.trial_service().compute_mac(&record);

    let trial_eval = service.trial_service().evaluate_record(&record, 2000);
    assert_eq!(trial_eval.state, TrialState::Active);

    let trial_decision = service.decide("plugin:dnote", None, Some(&trial_eval), true);
    assert!(trial_decision.allowed);
    assert_eq!(trial_decision.status, "trial");

    // Tampered trial record fails closed
    record.expires_at = 999999; // Attacker extends trial without valid MAC
    let tampered_eval = service.trial_service().evaluate_record(&record, 2000);
    assert_eq!(tampered_eval.state, TrialState::Tampered);

    let tampered_decision = service.decide("plugin:dnote", None, Some(&tampered_eval), true);
    assert!(!tampered_decision.allowed);
    assert_eq!(tampered_decision.status, "trial-tampered");
}

// -----------------------------------------------------------------------------
// Invariant 9: Package Supply Chain & Product Scope
// -----------------------------------------------------------------------------
#[test]
fn test_invariant_9_product_scope_wildcard_matching() {
    let scope_all = vec!["*".to_string()];
    assert!(ProductScope::matches(&scope_all, "core"));
    assert!(ProductScope::matches(&scope_all, "plugin:dnote"));

    let scope_plugins = vec!["plugin:*".to_string()];
    assert!(ProductScope::matches(&scope_plugins, "plugin:dnote"));
    assert!(ProductScope::matches(&scope_plugins, "plugin:dcontainer"));
    assert!(!ProductScope::matches(&scope_plugins, "core"));
    assert!(!ProductScope::matches(&scope_plugins, "widget:clock"));

    let scope_exact = vec!["plugin:dnote".to_string()];
    assert!(ProductScope::matches(&scope_exact, "plugin:dnote"));
    assert!(!ProductScope::matches(&scope_exact, "plugin:dcontainer"));
}

// -----------------------------------------------------------------------------
// WireCodec and Freshness Tests
// -----------------------------------------------------------------------------
#[test]
fn test_wire_codec_and_freshness() {
    let event = make_event(1, ACTION_ISSUE, "comm", None, None, 1, 10);
    let wire_frame = WireCodec::encode_issuer_event(&event);
    assert_eq!(wire_frame["kind"], "issuer-event");

    let decoded = WireCodec::decode_envelope(&wire_frame).unwrap().unwrap();
    match decoded {
        DecodedEvent::Issuer(ev) => {
            assert_eq!(ev.event_id, event.event_id);
            assert_eq!(ev.sequence, 1);
        }
        _ => panic!("Expected DecodedEvent::Issuer"),
    }

    // Freshness
    let freshness = LicenseFreshness::new(Some(1000), 2000, vec![], vec![]);
    assert!(!freshness.stale);
    assert!(!freshness.forked);

    // Stale sync (age > 86400)
    let stale_freshness = LicenseFreshness::new(Some(1000), 100_000, vec![], vec![]);
    assert!(stale_freshness.stale);

    // Forked fresh
    let forked_freshness =
        LicenseFreshness::new(Some(1000), 2000, vec!["cert-op-1".to_string()], vec![]);
    assert!(forked_freshness.forked);
}
