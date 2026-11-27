//! Background turn registry and the `/turns` routes, ported from `test_turns.py`.

#![allow(clippy::unwrap_used)]

use dlabs_agent::turns::{self, TurnRegistry};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn recording_notify(fail: bool) -> (Arc<Mutex<Vec<String>>>, turns::NotifyFn) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&calls);
    let notify: turns::NotifyFn = Arc::new(move |url: String| {
        let sink = Arc::clone(&sink);
        Box::pin(async move {
            sink.lock().unwrap().push(url);
            if fail { Err("refused".to_string()) } else { Ok(()) }
        })
    });
    (calls, notify)
}

async fn settle(registry: &Arc<TurnRegistry>) {
    for _ in 0..200 {
        if registry.get("turn-00000001").is_some_and(|t| !t.running) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

#[tokio::test]
async fn a_turn_keeps_its_result_and_fires_the_callback_once() {
    let (calls, notify) = recording_notify(false);
    let registry = Arc::new(TurnRegistry::with_timing(notify, Duration::from_secs(60), vec![Duration::ZERO]));

    let work = Box::pin(async { (200, json!({ "reply": "hi" })) });
    registry.start("turn-00000001", work, Some("http://127.0.0.1:1/api/ai-chat/turns/turn-00000001/done".into())).unwrap();
    assert!(registry.get("turn-00000001").unwrap().running);

    settle(&registry).await;
    let done = registry.get("turn-00000001").unwrap();
    assert!(!done.running);
    assert_eq!(done.http_status, 200);
    assert_eq!(done.body, json!({ "reply": "hi" }));
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert_eq!(calls.lock().unwrap()[0], "http://127.0.0.1:1/api/ai-chat/turns/turn-00000001/done");
}

#[tokio::test]
async fn a_panicking_worker_becomes_a_500_result() {
    let (_calls, notify) = recording_notify(false);
    let registry = Arc::new(TurnRegistry::with_timing(notify, Duration::from_secs(60), vec![]));
    let work = Box::pin(async { panic!("boom") });
    registry.start("turn-00000002", work, None).unwrap();

    for _ in 0..200 {
        let turn = registry.get("turn-00000002").unwrap();
        if !turn.running {
            assert_eq!(turn.http_status, 500);
            let message = turn.body["error"].as_str().unwrap_or_default();
            assert!(message.contains("aichatd failed to process the message"), "{message}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    panic!("the turn never finished");
}

#[tokio::test]
async fn a_turn_id_is_used_once_and_prune_drops_finished_turns() {
    let (_calls, notify) = recording_notify(false);
    let registry = Arc::new(TurnRegistry::with_timing(notify, Duration::from_millis(10), vec![]));
    registry.start("turn-00000003", Box::pin(async { (200, json!({})) }), None).unwrap();
    let err = registry.start("turn-00000003", Box::pin(async { (200, json!({})) }), None).unwrap_err();
    assert_eq!(err, turns::DUPLICATE);

    tokio::time::sleep(Duration::from_millis(30)).await;
    registry.prune();
    assert!(registry.get("turn-00000003").is_none(), "finished turns expire after the TTL");
}

#[tokio::test(flavor = "current_thread")]
async fn a_failing_callback_is_retried_three_times_then_dropped() {
    let (calls, notify) = recording_notify(true);
    let registry = Arc::new(TurnRegistry::with_timing(notify, Duration::from_secs(60), vec![Duration::ZERO; 3]));
    registry.start("turn-00000004", Box::pin(async { (200, json!({})) }), Some("http://127.0.0.1:1/x".into())).unwrap();

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(calls.lock().unwrap().len(), 3);
    assert!(!registry.get("turn-00000004").unwrap().running, "the result survives a dead callback");
}

#[test]
fn only_the_loopback_endpoint_of_this_turn_is_a_callback() {
    let id = "turn-0000abcd";
    for ok in [
        format!("http://127.0.0.1:15800/api/ai-chat/turns/{id}/done"),
        format!("http://localhost/api/ai-chat/turns/{id}/done"),
        format!("http://[::1]:9/api/ai-chat/turns/{id}/done"),
    ] {
        assert_eq!(turns::callback_url(&ok, id).unwrap(), ok);
    }
    for bad in [
        format!("https://127.0.0.1/api/ai-chat/turns/{id}/done"),
        format!("http://example.com/api/ai-chat/turns/{id}/done"),
        format!("http://127.0.0.1/api/ai-chat/turns/other-turn/done"),
        format!("http://127.0.0.1/api/ai-chat/{id}/state"),
        format!("http://127.0.0.1/api/ai-chat/turns/{id}/done/extra"),
    ] {
        assert!(turns::callback_url(&bad, id).is_err(), "{bad} must be refused");
    }
}

#[test]
fn turn_ids_are_8_to_64_letters_digits_or_dashes() {
    assert!(turns::valid_turn_id("turn-0000abcd"));
    assert!(!turns::valid_turn_id("short"));
    assert!(!turns::valid_turn_id("has space in it"));
    assert!(!turns::valid_turn_id(&"a".repeat(65)));
    assert!(turns::valid_turn_id(&"a".repeat(64)));
}

// ---------- routes ----------

use dlabs_agent::{AgentManager, MockDriver};
use dlabs_agent::api::{AgentServerConfig, start_agent_server};

async fn daemon() -> String {
    let manager = Arc::new(AgentManager::new(Arc::new(MockDriver::new())));
    let config = AgentServerConfig { addr: "127.0.0.1:0".parse().unwrap(), allow_origin: "*".into() };
    let handle = start_agent_server(config, manager).await.unwrap();
    let base = format!("http://{}", handle.addr);
    std::mem::forget(handle);
    base
}

#[tokio::test]
async fn turns_answer_202_then_the_messages_body_and_unknown_ids_404() {
    let base = daemon().await;
    let http = reqwest::Client::new();
    let id = "turn-route-0001";
    let started: Value = http
        .post(format!("{base}/v1/sessions/s-turn/turns"))
        .json(&json!({ "text": "hi", "turn_id": id }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(started, json!({ "turn_id": id, "status": "running" }));

    let duplicate = http
        .post(format!("{base}/v1/sessions/s-turn/turns"))
        .json(&json!({ "text": "hi", "turn_id": id }))
        .send()
        .await
        .unwrap();
    assert_eq!(duplicate.status(), reqwest::StatusCode::CONFLICT);

    let mut done = Value::Null;
    for _ in 0..200 {
        let turn: Value = http.get(format!("{base}/v1/turns/{id}")).send().await.unwrap().json().await.unwrap();
        if turn["status"] == "done" {
            done = turn;
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(done["status"], "done");
    assert_eq!(done["http_status"], 200);
    assert!(done["body"]["reply"].is_string(), "the body is the /messages answer: {done}");

    let unknown = http.get(format!("{base}/v1/turns/turn-unknown-1")).send().await.unwrap();
    assert_eq!(unknown.status(), reqwest::StatusCode::NOT_FOUND);
    let body: Value = unknown.json().await.unwrap();
    assert!(body["error"].as_str().unwrap().contains("Unknown turn"));

    let bad = http
        .post(format!("{base}/v1/sessions/s-turn/turns"))
        .json(&json!({ "text": "hi", "turn_id": "short" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);

    let bad_callback = http
        .post(format!("{base}/v1/sessions/s-turn/turns"))
        .json(&json!({ "text": "hi", "turn_id": "turn-route-0002", "callback_url": "http://example.com/x" }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_callback.status(), reqwest::StatusCode::UNPROCESSABLE_ENTITY);
}
