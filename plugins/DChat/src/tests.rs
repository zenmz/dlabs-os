//! Ports of upstream `plugins/DChat/Tests/Feature/*` (GroupStore, GroupMailboxFold, OfferGate, PackageOffer, InstallPushedPackageJob).

use serde_json::{Value, json};
use std::io::Write;

use crate::env::{Env, Installed};
use crate::testenv::{ME, MockEnv, sha};
use crate::{groups, transfer};

const PEER: &str = "d5fec45e2297112ea7db2a104514463581055c511c9f137a70d801182424b49c";
const ANI: &str = "00efff8fa6d092cc0cb9a2d6d066f1083549f115c429362cf0c3bfd518c4788e";
const ASING: &str = "9999999999999999999999999999999999999999999999999999999999999999";
const TOPIC: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const K0: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const K1: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn body(r: &dlabs_plugin_sdk::prelude::Response) -> Value {
    serde_json::from_slice(&r.body).unwrap()
}

fn job_state(env: &MockEnv, id: &str) -> String {
    transfer::find_job(env, id).unwrap().unwrap().state
}

fn count_jobs(env: &MockEnv) -> i64 {
    env.query("SELECT COUNT(*) AS n FROM dchat_package_jobs", &[]).unwrap()[0]["n"].parse().unwrap()
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in files {
        w.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(content.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn installed(kind: &str, slug: &str, protected: bool) -> Installed {
    Installed {
        kind: kind.into(),
        slug: slug.into(),
        name: slug.to_uppercase(),
        version: Some("1.0.0".into()),
        protected,
        has_daemon: false,
        has_frontend: true,
    }
}

// ---------- GroupStoreTest ----------

fn group_payload(over: Value) -> Vec<u8> {
    let mut p = json!({
        "id": "g-111111111111",
        "title": "Tim Rilis",
        "members": [ANI],
        "keys": [{ "hex": K0, "epoch": 0 }],
        "createdAt": 1000,
        "updatedAt": 2000,
    });
    for (k, v) in over.as_object().unwrap() {
        p[k] = v.clone();
    }
    p.to_string().into_bytes()
}

fn put_group(env: &MockEnv, over: Value) -> dlabs_plugin_sdk::prelude::Response {
    groups::upsert(env, "en", TOPIC, &group_payload(over)).unwrap()
}

#[test]
fn group_round_trips_through_store() {
    let env = MockEnv::new();
    assert_eq!(put_group(&env, json!({})).status, 200);
    let list = body(&groups::index(&env, "en").unwrap());
    let g = &list["groups"][0];
    assert_eq!(g["topic"], TOPIC);
    assert_eq!(g["title"], "Tim Rilis");
    assert_eq!(g["members"], json!([ANI]));
    assert_eq!(g["keyHex"], K0);
    assert_eq!(g["updatedAt"], 2000);
}

#[test]
fn group_key_is_not_stored_plain() {
    let env = MockEnv::new();
    put_group(&env, json!({}));
    let raw = &env.query("SELECT keys FROM dchat_groups", &[]).unwrap()[0]["keys"];
    assert!(!raw.contains(K0));
}

#[test]
fn group_keys_merge_and_stale_data_does_not_overwrite_newer() {
    let env = MockEnv::new();
    put_group(&env, json!({ "title": "Nama Baru", "keys": [{ "hex": K1, "epoch": 1 }], "updatedAt": 5000 }));
    let g = body(&put_group(&env, json!({ "title": "Nama Lama", "updatedAt": 3000 })))["group"].clone();
    assert_eq!(g["title"], "Nama Baru");
    assert_eq!(g["keyHex"], K1);
    assert_eq!(g["keys"][1]["hex"], K0);
}

#[test]
fn group_admins_avatar_and_rotation_are_stored() {
    let env = MockEnv::new();
    let img = "data:image/jpeg;base64,AAAA";
    put_group(&env, json!({ "admins": [ME], "avatar": img, "keyRotatedAt": 7000 }));
    put_group(&env, json!({ "admins": [ME], "avatar": img, "keyRotatedAt": 10, "updatedAt": 2500 }));
    let g = body(&groups::index(&env, "en").unwrap())["groups"][0].clone();
    assert_eq!(g["admins"], json!([ME]));
    assert_eq!(g["avatar"], img);
    assert_eq!(g["keyRotatedAt"], 7000);
}

#[test]
fn group_rejects_bad_avatar_and_malformed_key() {
    let env = MockEnv::new();
    assert_eq!(put_group(&env, json!({ "avatar": "javascript:alert(1)" })).status, 422);
    assert_eq!(put_group(&env, json!({ "keys": [{ "hex": "bukan-hex", "epoch": 0 }] })).status, 422);
}

#[test]
fn group_self_is_not_stored_as_member() {
    let env = MockEnv::new();
    let g = body(&put_group(&env, json!({ "members": [ANI, ME] })))["group"].clone();
    assert_eq!(g["members"], json!([ANI]));
}

#[test]
fn groups_of_other_identity_are_hidden_and_delete_works() {
    let env = MockEnv::new();
    put_group(&env, json!({}));
    *env.me.borrow_mut() = Some(ANI.into());
    assert_eq!(body(&groups::index(&env, "en").unwrap())["groups"], json!([]));
    *env.me.borrow_mut() = Some(ME.into());
    assert_eq!(groups::destroy(&env, "en", TOPIC).unwrap().status, 200);
    assert_eq!(body(&groups::index(&env, "en").unwrap())["groups"], json!([]));
}

#[test]
fn groups_answer_503_when_node_is_down() {
    let env = MockEnv::new();
    *env.me.borrow_mut() = None;
    let r = groups::index(&env, "en").unwrap();
    assert_eq!(r.status, 503);
    assert_eq!(body(&r)["key"], "dchat::errors.daemon_unreachable");
}

#[test]
fn plaintext_keys_from_earlier_builds_are_still_read() {
    let env = MockEnv::new();
    env.execute(
        "INSERT INTO dchat_groups (owner_endpoint_id, topic, gid, title, members, keys) VALUES (?, ?, 'g', 't', '[]', ?)",
        &[ME, TOPIC, &json!([{ "hex": K0, "epoch": 0 }]).to_string()],
    )
    .unwrap();
    assert_eq!(body(&groups::index(&env, "en").unwrap())["groups"][0]["keyHex"], K0);
}

// ---------- GroupMailboxFoldTest ----------

fn group_env() -> MockEnv {
    let env = MockEnv::new();
    put_group(&env, json!({ "members": [ANI], "keys": [{ "hex": K1, "epoch": 1 }, { "hex": K0, "epoch": 0 }] }));
    env
}

fn gframe(payload: Value, sender: &str, msg_type: &str) -> Value {
    json!({ "type": "mailbox", "app": "dchat", "msg_type": msg_type, "id": "x", "payload": payload.to_string(), "sender": sender })
}

#[test]
fn member_message_is_written_with_latest_key_registered_last() {
    let env = group_env();
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 123, "text": "halo" }), ANI, "gmsg"));
    let keys: Vec<String> = env.doc_keys.borrow().iter().map(|k| k.1.clone()).collect();
    assert_eq!(keys, vec![K0.to_string(), K1.to_string()]);
    assert_eq!(
        *env.puts.borrow(),
        vec![(TOPIC.to_string(), format!("msg:{ANI}:123"), json!({ "text": "halo", "replyTo": null, "origin": "human" }))]
    );
}

#[test]
fn group_copies_from_forged_authors_non_members_unknown_groups_and_1to1_are_ignored() {
    let env = group_env();
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 1, "text": "palsu" }), ASING, "gmsg"));
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ASING, "ts": 1, "text": "x" }), ASING, "gmsg"));
    groups::fold_group_message(&env, &gframe(json!({ "topic": "2".repeat(64), "author": ANI, "ts": 1, "text": "x" }), ANI, "gmsg"));
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 1, "text": "x" }), ANI, "msg"));
    assert!(env.puts.borrow().is_empty());
}

#[test]
fn group_key_registration_failure_writes_no_plaintext() {
    let env = group_env();
    env.key_fails.set(true);
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 1, "text": "x" }), ANI, "gmsg"));
    assert!(env.puts.borrow().is_empty());
}

#[test]
fn group_system_and_file_messages_are_shaped_like_the_sender() {
    let env = group_env();
    let sys = json!({ "type": "leave", "members": [] });
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 5, "text": "keluar", "sys": sys }), ANI, "gmsg"));
    let file = json!({ "id": "c".repeat(64), "name": "a.png", "size": 3 });
    groups::fold_group_message(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 6, "file": file }), ANI, "gmsg"));
    let puts = env.puts.borrow();
    assert_eq!(puts[0].2, json!({ "text": "keluar", "sys": sys, "origin": "human" }));
    assert_eq!(puts[1].2, json!({ "file": file, "origin": "human" }));
    assert_eq!(*env.pulls.borrow(), vec![(ANI.to_string(), "c".repeat(64))]);
}

// ---------- OfferGateTest (receiving side) ----------

fn frame(sender: &str, msg_type: &str, body: Value) -> Value {
    json!({ "type": "mailbox", "app": "dchat", "msg_type": msg_type, "id": "x", "payload": body.to_string(), "sender": sender })
}

fn offer_body(job_id: &str) -> Value {
    json!({ "job_id": job_id, "slug": "dkit", "type": "plugin", "name": "DKit", "version": "1.0.0", "sha256": "ab".repeat(32), "size": 2048 })
}

fn incoming_offer(env: &MockEnv, sender: &str, job_id: &str) {
    transfer::on_frame(env, &frame(sender, "install-request", offer_body(job_id)));
}

#[test]
fn incoming_offer_installs_nothing_even_from_unknown_sender() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    incoming_offer(&env, ASING, "JOB-ASING");
    let job = transfer::find_job(&env, "JOB-1").unwrap().unwrap();
    assert_eq!((job.state.as_str(), job.direction.as_str(), job.size), ("offered", "inbound", 2048));
    assert_eq!(job_state(&env, "JOB-ASING"), "offered");
    assert!(env.jobs.borrow().is_empty());
}

#[test]
fn install_ready_without_decision_does_not_install() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    transfer::on_frame(&env, &frame(PEER, "install-ready", json!({ "job_id": "JOB-1" })));
    assert!(env.jobs.borrow().is_empty());
    assert_eq!(job_state(&env, "JOB-1"), "offered");
}

#[test]
fn accept_replies_then_install_ready_queues_install() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    let r = transfer::accept_http(&env, "en", "JOB-1").unwrap();
    assert_eq!(r.status, 200);
    assert_eq!(body(&r)["job"]["state"], "accepted");
    let sent = env.sent.borrow().last().cloned().unwrap();
    assert_eq!((sent.recipient.as_str(), sent.msg_type.as_str(), sent.id.as_str()), (PEER, "install-accept", "install-accept:JOB-1"));
    assert!(env.jobs.borrow().is_empty());

    transfer::on_frame(&env, &frame(ASING, "install-ready", json!({ "job_id": "JOB-1" })));
    assert!(env.jobs.borrow().is_empty());
    transfer::on_frame(&env, &frame(PEER, "install-ready", json!({ "job_id": "JOB-1" })));
    assert_eq!(*env.jobs.borrow(), vec![(transfer::INSTALL_JOB.to_string(), json!({ "job_id": "JOB-1" }))]);
}

#[test]
fn decline_marks_declined_and_cannot_be_decided_again() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    assert_eq!(transfer::decline_http(&env, "en", "JOB-1", b"").unwrap().status, 200);
    assert_eq!(job_state(&env, "JOB-1"), "declined");
    let reply = env.sent.borrow().last().cloned().unwrap();
    assert_eq!(reply.payload["reason"], "Declined on the receiving node.");
    let r = transfer::accept_http(&env, "en", "JOB-1").unwrap();
    assert_eq!(r.status, 422);
    assert_eq!(body(&r)["key"], "dchat::errors.offer_not_pending");
}

#[test]
fn decision_on_unknown_or_outbound_job_is_404() {
    let env = MockEnv::new();
    let r = transfer::accept_http(&env, "en", "NOPE").unwrap();
    assert_eq!(r.status, 404);
    assert_eq!(body(&r)["key"], "dchat::errors.job_not_found");
}

#[test]
fn unreachable_sender_fails_the_decision_with_502() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    env.mailbox_fails.set(true);
    let r = transfer::accept_http(&env, "en", "JOB-1").unwrap();
    assert_eq!(r.status, 502);
    assert_eq!(body(&r)["key"], "dchat::errors.decide_failed");
}

#[test]
fn expired_offer_cannot_be_accepted() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    env.now.set(env.now.get() + chrono::Duration::days(transfer::OFFER_TTL_DAYS + 1));
    let r = transfer::accept_http(&env, "en", "JOB-1").unwrap();
    assert_eq!(r.status, 422);
    assert_eq!(body(&r)["key"], "dchat::errors.offer_expired");
    assert_eq!(job_state(&env, "JOB-1"), "expired");
}

#[test]
fn per_sender_offer_cap_rejects_with_reason() {
    let env = MockEnv::new();
    for i in 0..=transfer::MAX_PENDING_PER_SENDER {
        incoming_offer(&env, PEER, &format!("JOB-{i}"));
    }
    assert_eq!(count_jobs(&env), transfer::MAX_PENDING_PER_SENDER);
    let reply = env.sent.borrow().last().cloned().unwrap();
    assert_eq!(reply.msg_type, "install-decline");
    assert_eq!(reply.payload["reason"], "This node is already holding 3 undecided offers from you.");
}

#[test]
fn duplicate_offer_frame_is_recorded_once() {
    let env = MockEnv::new();
    incoming_offer(&env, PEER, "JOB-1");
    incoming_offer(&env, PEER, "JOB-1");
    assert_eq!(count_jobs(&env), 1);
}

#[test]
fn trusted_sender_is_accepted_immediately() {
    let env = MockEnv::new();
    groups::allow_auto_sender(&env, json!({ "endpoint_id": PEER }).to_string().as_bytes()).unwrap();
    incoming_offer(&env, PEER, "JOB-1");
    assert_eq!(job_state(&env, "JOB-1"), "accepted");
    assert_eq!(env.sent_types(), vec!["install-accept"]);
}

#[test]
fn legacy_app_frames_are_declined_not_recorded() {
    let env = MockEnv::new();
    let mut f = frame(PEER, "adopt-request", json!({}));
    f["app"] = json!("dnode");
    transfer::on_frame(&env, &f);
    let mut f = frame(PEER, "install-request", offer_body("JOB-1"));
    f["app"] = json!("dnode");
    transfer::on_frame(&env, &f);
    assert_eq!(count_jobs(&env), 0);
    let sent = env.sent.borrow();
    assert_eq!((sent[0].app.as_str(), sent[0].msg_type.as_str()), ("dnode", "adopt-response"));
    assert_eq!((sent[1].msg_type.as_str(), sent[1].id.as_str()), ("install-decline", "install-decline:JOB-1"));
    assert_eq!(sent[1].payload["accepted"], false);
}

#[test]
fn non_hex_sha256_and_other_apps_are_never_recorded() {
    let env = MockEnv::new();
    let mut bad = offer_body("JOB-1");
    bad["sha256"] = json!("bukan-hex");
    transfer::on_frame(&env, &frame(PEER, "install-request", bad));
    let mut other = frame(PEER, "install-request", offer_body("JOB-2"));
    other["app"] = json!("dmarket");
    transfer::on_frame(&env, &other);
    assert_eq!(count_jobs(&env), 0);
}

// ---------- PackageOfferTest (sending side) ----------

fn sender_env() -> MockEnv {
    let env = MockEnv::new();
    env.installed.borrow_mut().extend([installed("plugin", "dnote", false), installed("plugin", "dchat", true)]);
    env.exports.borrow_mut().insert(("plugin".into(), "dnote".into()), zip_of(&[("manifest.json", r#"{"slug":"dnote"}"#)]));
    env
}

fn offer(env: &MockEnv) -> transfer::Job {
    transfer::offer(env, PEER, "plugin", "dnote").unwrap()
}

#[test]
fn offering_stores_the_artifact_and_sends_metadata_only() {
    let env = sender_env();
    let job = offer(&env);
    assert_eq!(job.state, "offered");
    let path = job.artifact_path.clone().unwrap();
    assert!(env.files.borrow().contains_key(&path));
    assert!(env.blob_sends.borrow().is_empty());
    let sent = env.sent.borrow()[0].clone();
    assert_eq!((sent.msg_type.as_str(), sent.id), ("install-request", format!("install:{}", job.job_id)));
    assert_eq!(sent.payload["sha256"], job.sha256);
    assert_eq!(sent.payload["size"], job.size);
    // Undecided offers have no bytes in any blob store, so nothing is pinned yet.
    assert!(env.pins.borrow().is_empty());
}

#[test]
fn protected_or_uninstalled_package_cannot_be_offered() {
    let env = sender_env();
    let r = transfer::offer_http(&env, "en", json!({ "endpoint_id": PEER, "type": "plugin", "slug": "dchat" }).to_string().as_bytes());
    assert_eq!((r.status, body(&r)["key"].clone()), (422, json!("dchat::errors.protected_package")));
    let r = transfer::offer_http(&env, "en", json!({ "endpoint_id": PEER, "type": "plugin", "slug": "tak-ada" }).to_string().as_bytes());
    assert_eq!((r.status, body(&r)["key"].clone()), (422, json!("dchat::errors.package_not_installed")));
    let r = transfer::offer_http(&env, "en", json!({ "endpoint_id": "x", "type": "app", "slug": "dnote" }).to_string().as_bytes());
    assert_eq!(r.status, 422);
    assert!(body(&r)["errors"]["endpoint_id"].is_array() && body(&r)["errors"]["type"].is_array());
}

#[test]
fn unreachable_peer_fails_the_offer_and_drops_the_artifact() {
    let env = sender_env();
    env.mailbox_fails.set(true);
    let r = transfer::offer_http(&env, "en", json!({ "endpoint_id": PEER, "type": "plugin", "slug": "dnote" }).to_string().as_bytes());
    assert_eq!((r.status, body(&r)["key"].clone()), (502, json!("dchat::errors.push_failed")));
    assert!(env.files.borrow().is_empty());
    let row = &env.query("SELECT state FROM dchat_package_jobs", &[]).unwrap()[0];
    assert_eq!(row["state"], "failed");
}

fn accept_frame(job_id: &str, sender: &str) -> Value {
    frame(sender, "install-accept", json!({ "job_id": job_id }))
}

#[test]
fn acceptance_pushes_bytes_then_signals_ready() {
    let env = sender_env();
    let job = offer(&env);
    transfer::on_frame(&env, &accept_frame(&job.job_id, PEER));
    assert_eq!(job_state(&env, &job.job_id), "accepted");
    let (name, payload) = env.jobs.borrow()[0].clone();
    assert_eq!(name, transfer::DELIVER_JOB);
    transfer::deliver_accepted(&env, payload["job_id"].as_str().unwrap()).unwrap();

    assert_eq!(job_state(&env, &job.job_id), "sent");
    assert_eq!(env.blob_sends.borrow().len(), 1);
    assert_eq!(env.pins.borrow().get(&job.sha256), Some(&true));
    assert_eq!(env.sent_types(), vec!["install-request", "install-ready"]);
}

#[test]
fn blob_id_not_matching_sha256_fails_transfer() {
    let env = sender_env();
    let job = offer(&env);
    *env.blob_id_override.borrow_mut() = Some("ff".repeat(32));
    transfer::on_frame(&env, &accept_frame(&job.job_id, PEER));
    assert!(transfer::deliver_accepted(&env, &job.job_id).is_err());
    assert_eq!(job_state(&env, &job.job_id), "failed");
    assert!(env.files.borrow().is_empty());
    assert!(!env.sent_types().contains(&"install-ready".to_string()));
}

#[test]
fn acceptance_from_other_endpoint_is_ignored() {
    let env = sender_env();
    let job = offer(&env);
    transfer::on_frame(&env, &accept_frame(&job.job_id, ASING));
    assert_eq!(job_state(&env, &job.job_id), "offered");
    assert!(env.jobs.borrow().is_empty());
}

#[test]
fn decline_removes_artifact_from_disk() {
    let env = sender_env();
    let job = offer(&env);
    transfer::on_frame(&env, &frame(PEER, "install-decline", json!({ "job_id": job.job_id, "reason": "tidak sekarang" })));
    let job = transfer::find_job(&env, &job.job_id).unwrap().unwrap();
    assert_eq!((job.state.as_str(), job.reason.as_deref()), ("declined", Some("tidak sekarang")));
    assert!(env.files.borrow().is_empty());
}

#[test]
fn install_result_settles_and_unpins() {
    let env = sender_env();
    let job = offer(&env);
    transfer::on_frame(&env, &accept_frame(&job.job_id, PEER));
    transfer::deliver_accepted(&env, &job.job_id).unwrap();
    transfer::on_frame(&env, &frame(PEER, "install-result", json!({ "job_id": job.job_id, "state": "done", "version": "2.0.0" })));
    let done = transfer::find_job(&env, &job.job_id).unwrap().unwrap();
    assert_eq!((done.state.as_str(), done.version.as_deref()), ("done", Some("2.0.0")));
    assert_eq!(env.pins.borrow().get(&job.sha256), Some(&false));
}

// ---------- InstallPushedPackageJobTest ----------

fn staged(env: &MockEnv, slug: &str, zip: Vec<u8>, state: &str) -> String {
    let hash = sha(&zip);
    env.peer_blobs.borrow_mut().insert(hash.clone(), zip);
    let job_id = format!("JOB-{slug}");
    env.execute(
        "INSERT INTO dchat_package_jobs (job_id, direction, peer_endpoint_id, slug, type, artifact_sha256, size, state) VALUES (?, 'inbound', ?, ?, 'plugin', ?, 1, ?)",
        &[&job_id, PEER, slug, &hash, state],
    )
    .unwrap();
    job_id
}

#[test]
fn accepted_package_is_pulled_verified_installed_and_reported() {
    let env = MockEnv::new();
    let zip = zip_of(&[("manifest.json", r#"{"slug":"dkit","version":"1.0.0"}"#), ("frontend/main.js", "//")]);
    let id = staged(&env, "dkit", zip.clone(), "accepted");
    transfer::install_pushed(&env, &id).unwrap();
    assert_eq!(*env.imports.borrow(), vec![("plugin".to_string(), zip)]);
    let job = transfer::find_job(&env, &id).unwrap().unwrap();
    assert_eq!((job.state.as_str(), job.version.as_deref()), ("done", Some("9.9.9")));
    let report = env.sent.borrow().last().cloned().unwrap();
    assert_eq!((report.msg_type.as_str(), report.id), ("install-result", format!("install-result:{id}:done")));
}

#[test]
fn protected_package_is_rejected_and_job_marked_failed() {
    let env = MockEnv::new();
    env.installed.borrow_mut().push(installed("plugin", "dsystem", true));
    let id = staged(&env, "dsystem", zip_of(&[("manifest.json", r#"{"slug":"dsystem"}"#)]), "accepted");
    assert!(transfer::install_pushed(&env, &id).is_err());
    let job = transfer::find_job(&env, &id).unwrap().unwrap();
    assert_eq!(job.state, "failed");
    assert_eq!(job.reason.as_deref(), Some("Packages shipped with the OS cannot be overwritten by a delivery from another node."));
    assert!(env.imports.borrow().is_empty());
}

#[test]
fn transfer_disguised_as_protected_package_is_rejected() {
    let env = MockEnv::new();
    let id = staged(&env, "dkit", zip_of(&[("manifest.json", r#"{"slug":"dkit","protected":true}"#)]), "accepted");
    assert!(transfer::install_pushed(&env, &id).is_err());
    assert_eq!(job_state(&env, &id), "failed");
    assert!(env.imports.borrow().is_empty());
}

#[test]
fn sha256_mismatch_fails_before_zip_is_opened() {
    let env = MockEnv::new();
    let zip = zip_of(&[("manifest.json", r#"{"slug":"dkit"}"#)]);
    let id = staged(&env, "dkit", zip.clone(), "accepted");
    let fake = "ab".repeat(32);
    env.blobs.borrow_mut().insert(fake.clone(), zip);
    env.execute("UPDATE dchat_package_jobs SET artifact_sha256 = ? WHERE job_id = ?", &[&fake, &id]).unwrap();
    let err = transfer::install_pushed(&env, &id).unwrap_err();
    assert!(err.contains("sha256"), "{err}");
    assert_eq!(job_state(&env, &id), "failed");
}

#[test]
fn missing_runner_or_npm_refuses_daemon_and_frontend_packages() {
    let env = MockEnv::new();
    env.caps.borrow_mut().daemon_runner = false;
    let id = staged(&env, "dd", zip_of(&[("manifest.json", r#"{"slug":"dd","daemon":{}}"#)]), "accepted");
    assert!(transfer::install_pushed(&env, &id).unwrap_err().contains("daemon runner"));
    env.caps.borrow_mut().frontend_build = false;
    let id = staged(&env, "df", zip_of(&[("manifest.json", r#"{"slug":"df"}"#), ("frontend/main.js", "")]), "accepted");
    assert!(transfer::install_pushed(&env, &id).unwrap_err().contains("npm"));
}

#[test]
fn sender_without_bytes_and_slug_mismatch_fail() {
    let env = MockEnv::new();
    let id = staged(&env, "dkit", zip_of(&[("manifest.json", r#"{"slug":"other"}"#)]), "accepted");
    assert!(transfer::install_pushed(&env, &id).unwrap_err().contains("slug"));
    env.execute("INSERT INTO dchat_package_jobs (job_id, direction, peer_endpoint_id, slug, type, artifact_sha256, size, state) VALUES ('J2', 'inbound', ?, 'x', 'plugin', ?, 1, 'accepted')", &[PEER, &"cd".repeat(32)]).unwrap();
    assert!(transfer::install_pushed(&env, "J2").unwrap_err().contains("does not have the artifact"));
}

#[test]
fn finished_job_is_not_run_again() {
    let env = MockEnv::new();
    let id = staged(&env, "dkit", zip_of(&[("manifest.json", r#"{"slug":"dkit"}"#)]), "done");
    transfer::install_pushed(&env, &id).unwrap();
    assert_eq!(job_state(&env, &id), "done");
    assert!(env.pulls.borrow().is_empty());
}

// ---------- full inbound dispatch ----------

#[test]
fn inbound_dispatch_runs_every_listener() {
    let env = group_env();
    crate::on_inbound(&env, &frame(PEER, "install-request", offer_body("JOB-1")).to_string());
    crate::on_inbound(&env, &gframe(json!({ "topic": TOPIC, "author": ANI, "ts": 9, "text": "g" }), ANI, "gmsg").to_string());
    crate::on_inbound(&env, "not json");
    assert_eq!(job_state(&env, "JOB-1"), "offered");
    assert_eq!(env.puts.borrow().len(), 1);
}

#[test]
fn duplicate_install_ready_is_deduplicated_and_settled_job_is_noop() {
    let env = MockEnv::new();
    let zip = zip_of(&[("manifest.json", r#"{"slug":"dkit","version":"1.0.0"}"#)]);
    let id = staged(&env, "dkit", zip, "accepted");
    transfer::on_frame(&env, &frame(PEER, "install-ready", json!({ "job_id": id })));
    transfer::on_frame(&env, &frame(PEER, "install-ready", json!({ "job_id": id })));
    assert_eq!(env.jobs.borrow().len(), 1, "unique-key guard keeps one queued install job");
    assert!(env.enqueued_unique.borrow().contains(&(transfer::INSTALL_JOB.into(), format!("install-pushed:{id}"))));

    // First run completes and settles the job; subsequent re-delivery is a no-op.
    transfer::install_pushed(&env, &id).unwrap();
    assert_eq!(env.imports.borrow().len(), 1);
    transfer::install_pushed(&env, &id).unwrap();
    assert_eq!(env.imports.borrow().len(), 1);
}

#[test]
fn in_flight_pins_lists_only_sent_and_installing_transfers() {
    let env = sender_env();
    let job = offer(&env);
    assert!(transfer::in_flight_pins(&env).unwrap().is_empty(), "undecided offer must not be pinned");

    transfer::on_frame(&env, &accept_frame(&job.job_id, PEER));
    transfer::deliver_accepted(&env, &job.job_id).unwrap();
    assert_eq!(transfer::in_flight_pins(&env).unwrap(), vec![job.sha256.clone()]);

    transfer::on_frame(&env, &frame(PEER, "install-result", json!({ "job_id": job.job_id, "state": "done" })));
    assert!(transfer::in_flight_pins(&env).unwrap().is_empty());

    let id = staged(&env, "dkit", zip_of(&[("manifest.json", r#"{"slug":"dkit"}"#)]), "installing");
    let expected = transfer::find_job(&env, &id).unwrap().unwrap().sha256;
    assert_eq!(transfer::in_flight_pins(&env).unwrap(), vec![expected]);
}

#[test]
fn job_failure_reasons_use_the_user_locale() {
    let env = MockEnv::new();
    *env.locale.borrow_mut() = "id".into();
    let id = staged(&env, "dkit", zip_of(&[("manifest.json", r#"{"slug":"wrong"}"#)]), "accepted");
    let err = transfer::install_pushed(&env, &id).unwrap_err();
    let job = transfer::find_job(&env, &id).unwrap().unwrap();
    assert_eq!(err, "Slug di manifest artefak tak cocok dengan yang dikabarkan pengirim.");
    assert_eq!(job.reason.as_deref(), Some(err.as_str()));
    let report = env.sent.borrow().last().cloned().unwrap();
    assert_eq!(report.payload["reason"], err);
}

#[test]
fn redelivered_install_job_recovers_from_stuck_installing_state() {
    let env = MockEnv::new();
    let zip = zip_of(&[
        ("manifest.json", r#"{"slug":"dkit","name":"DKit","version":"1.0.0"}"#),
        ("frontend/dist/main.js", "export function mount() {}"),
    ]);
    let id = staged(&env, "dkit", zip, "installing");
    assert_eq!(transfer::in_flight_pins(&env).unwrap().len(), 1);

    transfer::install_pushed(&env, &id).unwrap();
    let job = transfer::find_job(&env, &id).unwrap().unwrap();
    assert_eq!(job.state, "done");
    assert!(transfer::in_flight_pins(&env).unwrap().is_empty());
}

#[test]
fn an_incoming_message_and_call_raise_one_notification_each() {
    let env = MockEnv::new();
    crate::on_inbound(
        &env,
        &json!({
            "type": "mailbox",
            "app": "dchat",
            "msg_type": "msg",
            "id": "m1",
            "sender": ANI,
            "payload": json!({ "topic": TOPIC, "author": ANI, "ts": 7, "text": "halo" }).to_string(),
        })
        .to_string(),
    );
    let notes = env.notifications.borrow();
    assert_eq!(notes.len(), 1, "one message, one notification");
    assert_eq!(notes[0]["kind"], "message");
    assert_eq!(notes[0]["group_key"], TOPIC);
    assert_eq!(notes[0]["body"], "halo");
    assert_eq!(notes[0]["intent"]["args"]["topic"], TOPIC);
    drop(notes);

    crate::on_inbound(
        &env,
        &json!({
            "type": "signal",
            "from": PEER,
            "data": { "t": "offer", "kind": "voice" },
        })
        .to_string(),
    );
    let notes = env.notifications.borrow();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[1]["kind"], "call");
    assert_eq!(notes[1]["priority"], "high");
    assert_eq!(notes[1]["body"], "Incoming voice call");
    drop(notes);

    crate::on_inbound(
        &env,
        &json!({ "type": "signal", "from": PEER, "data": { "t": "hangup" } }).to_string(),
    );
    assert_eq!(env.ringtone_stops.get(), 1, "a hangup stops the ringtone");
}
