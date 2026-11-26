#![allow(clippy::unwrap_used, clippy::expect_used, clippy::field_reassign_with_default)]

use dlabs_agent::api::{start_agent_server, AgentServerConfig};
use dlabs_agent::driver::anthropic_api::AnthropicApiDriver;
use dlabs_agent::driver::mock::MockDriver;
use dlabs_agent::driver::AgentDriver;
use dlabs_agent::manager::AgentManager;
use dlabs_agent::permission::{
    CallbackPermissionChecker, PermissionChecker, ToolDecision, WriteGuardPermissionChecker,
};
use dlabs_agent::types::{AgentEvent, SessionConfig};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn test_mock_driver_turn_and_streaming() {
    let driver = Arc::new(MockDriver::with_response("Hello from Antigravity Agent!"));
    let config = SessionConfig::default();
    let (tx, mut rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let driver_clone = driver.clone();
    let cfg_clone = config.clone();
    let turn_task = tokio::spawn(async move {
        driver_clone
            .run_turn(&cfg_clone, &[], "Test prompt", tx, cancel, None)
            .await
    });

    let mut events = Vec::new();
    while let Some(evt) = rx.recv().await {
        events.push(evt);
    }

    let turn_res = turn_task.await.unwrap().unwrap();
    assert_eq!(turn_res.reply, "Hello from Antigravity Agent!");
    assert_eq!(turn_res.usage.input_tokens, 10);
    assert_eq!(turn_res.usage.output_tokens, 15);

    // Verify streaming deltas were received
    let text_deltas: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            AgentEvent::TextDelta { delta } => Some(delta.clone()),
            _ => None,
        })
        .collect();
    assert!(!text_deltas.is_empty());
    assert_eq!(text_deltas.concat(), "Hello from Antigravity Agent!");

    // Verify terminal event
    let has_done = events.iter().any(|e| matches!(e, AgentEvent::Done { cancelled: false, .. }));
    assert!(has_done);
}

#[tokio::test]
async fn test_tool_permission_allowed_and_denied() {
    let tool_input = serde_json::json!({"path": "secret.txt"});
    let driver = Arc::new(MockDriver::with_tool_call(
        "WriteFile",
        tool_input.clone(),
        "File written successfully",
    ));

    // 1. Permission Denied case
    let deny_checker = Arc::new(CallbackPermissionChecker::new(Arc::new(
        |_tool, _input| Box::pin(async { ToolDecision::deny("Write operations prohibited in safe mode") }),
    )));

    let config = SessionConfig::default();
    let (tx, mut rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let res = driver
        .run_turn(
            &config,
            &[],
            "Write something",
            tx,
            cancel,
            Some(deny_checker),
        )
        .await;

    assert!(res.is_err());
    let err_msg = res.unwrap_err().to_string();
    assert!(err_msg.contains("Write operations prohibited"));

    let mut received_err = false;
    while let Some(evt) = rx.recv().await {
        if let AgentEvent::Error { message } = evt {
            assert!(message.contains("Write operations prohibited"));
            received_err = true;
        }
    }
    assert!(received_err);

    // 2. Permission Allowed case
    let allow_checker = Arc::new(CallbackPermissionChecker::new(Arc::new(
        |_tool, _input| Box::pin(async { ToolDecision::Allow }),
    )));

    let (tx2, mut rx2) = mpsc::channel(32);
    let cancel2 = CancellationToken::new();

    let res2 = driver
        .run_turn(
            &config,
            &[],
            "Write something",
            tx2,
            cancel2,
            Some(allow_checker),
        )
        .await;

    assert!(res2.is_ok());
    let mut tool_called = false;
    while let Some(evt) = rx2.recv().await {
        if let AgentEvent::ToolUse { name, .. } = evt {
            assert_eq!(name, "WriteFile");
            tool_called = true;
        }
    }
    assert!(tool_called);
}

#[tokio::test]
async fn test_turn_cancellation() {
    let driver = Arc::new(MockDriver::with_response("Long streaming message that will be cancelled"));
    let config = SessionConfig::default();
    let (tx, mut rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let cancel_trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(8)).await;
        cancel_trigger.cancel();
    });

    let res = driver
        .run_turn(&config, &[], "Cancel prompt", tx, cancel, None)
        .await;

    assert!(res.is_err());
    assert!(matches!(res.unwrap_err(), dlabs_agent::AgentError::Cancelled));

    let mut saw_done_cancelled = false;
    while let Some(evt) = rx.recv().await {
        if let AgentEvent::Done { cancelled: true, .. } = evt {
            saw_done_cancelled = true;
        }
    }
    assert!(saw_done_cancelled);
}

#[tokio::test]
async fn test_session_manager_lru_and_conflict() {
    let driver = Arc::new(MockDriver::new());
    let manager = AgentManager::new(driver).with_max_sessions(2);

    // Create session 1
    let mut cfg1 = SessionConfig::default();
    cfg1.session_id = "sess-1".to_string();
    let s1 = manager.get_or_create(cfg1).await.unwrap();

    // Create session 2
    let mut cfg2 = SessionConfig::default();
    cfg2.session_id = "sess-2".to_string();
    let _s2 = manager.get_or_create(cfg2).await.unwrap();

    assert_eq!(manager.active_count().await, 2);

    // Touch session 1 to make session 2 LRU
    {
        let mut sess1 = s1.lock().await;
        let _ = sess1.run_turn_sync("hello").await;
    }

    // Create session 3 -> evicts session 2
    let mut cfg3 = SessionConfig::default();
    cfg3.session_id = "sess-3".to_string();
    let _s3 = manager.get_or_create(cfg3).await.unwrap();

    assert_eq!(manager.active_count().await, 2);

    // Conflict check: request session 1 with isolated=true should conflict
    let mut cfg1_conflict = SessionConfig::default();
    cfg1_conflict.session_id = "sess-1".to_string();
    cfg1_conflict.isolated = true;

    let conflict_res = manager.get_or_create(cfg1_conflict).await;
    assert!(conflict_res.is_err());
    assert!(matches!(
        conflict_res.unwrap_err(),
        dlabs_agent::AgentError::SessionModeConflict(_)
    ));

    // Invalidate all
    let cleared = manager.invalidate_all().await;
    assert_eq!(cleared, 2);
    assert_eq!(manager.active_count().await, 0);
}

#[tokio::test]
async fn test_session_manager_refreshes_existing_session_config() {
    let manager = AgentManager::new(Arc::new(MockDriver::new()));
    let mut initial = SessionConfig::default();
    initial.session_id = "refresh-session".to_string();
    initial.model = Some("model-a".to_string());
    let session = manager.get_or_create(initial).await.unwrap();

    let mut refreshed = SessionConfig::default();
    refreshed.session_id = "refresh-session".to_string();
    refreshed.model = Some("model-b".to_string());
    refreshed.system_prompt = Some("new prompt".to_string());
    let same_session = manager.get_or_create(refreshed).await.unwrap();

    assert!(Arc::ptr_eq(&session, &same_session));
    let session = session.lock().await;
    assert_eq!(session.config.model.as_deref(), Some("model-b"));
    assert_eq!(session.config.system_prompt.as_deref(), Some("new prompt"));
    assert!(!session.config.started);
}

#[tokio::test]
async fn test_session_manager_uses_fallback_driver_after_primary_failure() {
    struct FailingDriver;

    #[async_trait::async_trait]
    impl AgentDriver for FailingDriver {
        async fn run_turn(
            &self,
            _config: &SessionConfig,
            _history: &[dlabs_agent::Message],
            _prompt: &str,
            _event_tx: mpsc::Sender<AgentEvent>,
            _cancel: CancellationToken,
            _permission_checker: Option<Arc<dyn PermissionChecker>>,
        ) -> Result<dlabs_agent::TurnResult, dlabs_agent::AgentError> {
            Err(dlabs_agent::AgentError::Process("primary failed".into()))
        }

        async fn probe_models(&self) -> Result<Vec<dlabs_agent::ModelInfo>, dlabs_agent::AgentError> {
            Err(dlabs_agent::AgentError::Process("primary probe failed".into()))
        }
    }

    let manager = AgentManager::new(Arc::new(FailingDriver))
        .with_fallback(Arc::new(MockDriver::with_response("fallback response")));
    let mut config = SessionConfig::default();
    config.session_id = "fallback-session".into();
    let session = manager.get_or_create(config).await.unwrap();
    let result = session.lock().await.run_turn_sync("hello").await.unwrap();

    assert_eq!(result.reply, "fallback response");
}

#[tokio::test]
async fn test_session_manager_refresh_keeps_started_state() {
    let manager = AgentManager::new(Arc::new(MockDriver::new()));
    let mut initial = SessionConfig::default();
    initial.session_id = "started-session".to_string();
    initial.started = true;
    let session = manager.get_or_create(initial).await.unwrap();

    let mut refreshed = SessionConfig::default();
    refreshed.session_id = "started-session".to_string();
    let _ = manager.get_or_create(refreshed).await.unwrap();

    assert!(session.lock().await.config.started);
}

#[tokio::test]
async fn test_write_guard_permission_checker() {
    let checker = WriteGuardPermissionChecker::new(None);
    // Non-write tool is allowed
    assert_eq!(
        checker
            .check_tool_permission("Read", &serde_json::json!({}))
            .await,
        ToolDecision::Allow
    );
    // Write tool with no peer URL is allowed
    assert_eq!(
        checker
            .check_tool_permission("Write", &serde_json::json!({}))
            .await,
        ToolDecision::Allow
    );
}

#[tokio::test]
async fn test_anthropic_api_driver_mock_stream() {
    // Setup a mock SSE HTTP server mimicking Anthropic Messages API
    use axum::response::sse::{Event, KeepAlive, Sse};
    use axum::routing::post;
    use axum::Router;

    let app = Router::new().route(
        "/v1/messages",
        post(|| async {
            let sse_events = vec![
                r#"{"type":"message_start","message":{"usage":{"input_tokens":12}}}"#,
                r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hello from "}}"#,
                r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Anthropic API!"}}"#,
                r#"{"type":"content_block_stop","index":0}"#,
                r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":8}}"#,
                r#"{"type":"message_stop"}"#,
            ];

            let stream = tokio_stream::iter(sse_events.into_iter().map(|msg| {
                Ok::<_, std::convert::Infallible>(Event::default().data(msg))
            }));

            Sse::new(stream).keep_alive(KeepAlive::default())
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let driver = AnthropicApiDriver::new(Some("sk-ant-test-key".to_string()))
        .with_endpoint(format!("http://{addr}/v1/messages"));

    let config = SessionConfig::default();
    let (tx, mut rx) = mpsc::channel(32);
    let cancel = CancellationToken::new();

    let res = driver
        .run_turn(&config, &[], "Hi", tx, cancel, None)
        .await
        .unwrap();

    assert_eq!(res.reply, "Hello from Anthropic API!");
    assert_eq!(res.usage.input_tokens, 12);
    assert_eq!(res.usage.output_tokens, 8);

    let mut deltas = Vec::new();
    while let Some(evt) = rx.recv().await {
        if let AgentEvent::TextDelta { delta } = evt {
            deltas.push(delta);
        }
    }
    assert_eq!(deltas.concat(), "Hello from Anthropic API!");
}

#[tokio::test]
async fn test_agent_http_server_endpoints() {
    let driver = Arc::new(MockDriver::with_response("HTTP Agent Server Reply"));
    let manager = Arc::new(AgentManager::new(driver));

    let server_cfg = AgentServerConfig {
        addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        allow_origin: "*".to_string(),
    };

    let handle = start_agent_server(server_cfg, manager).await.unwrap();
    let base = format!("http://{}", handle.addr);
    let client = reqwest::Client::new();

    // 1. GET /healthz
    let health: serde_json::Value = client
        .get(format!("{base}/healthz"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");

    // 2. GET /v1/models
    let models: serde_json::Value = client
        .get(format!("{base}/v1/models"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(models["models"].as_array().unwrap().len() >= 2);

    // 3. POST /v1/sessions/:id/messages
    let msg_resp: serde_json::Value = client
        .post(format!("{base}/v1/sessions/test-sess-1/messages"))
        .json(&serde_json::json!({
            "text": "Hello agent",
            "started": false
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(msg_resp["reply"], "HTTP Agent Server Reply");

    // 4. POST /v1/sessions/:id/isolated-messages
    let iso_resp: serde_json::Value = client
        .post(format!("{base}/v1/sessions/test-iso-sess/isolated-messages"))
        .json(&serde_json::json!({
            "text": "Hello isolated",
            "started": false,
            "scoped_mcp": {
                "url": "http://127.0.0.1:5758/mcp/agent",
                "token": "test-token"
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(iso_resp["reply"], "HTTP Agent Server Reply");

    // 5. POST /v1/sessions/:id/stream (SSE)
    let stream_resp = client
        .post(format!("{base}/v1/sessions/test-stream-sess/stream"))
        .json(&serde_json::json!({
            "text": "Stream please"
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(stream_resp.status(), reqwest::StatusCode::OK);

    let stream_text = stream_resp.text().await.unwrap();
    assert!(stream_text.contains("text_delta"));
    assert!(stream_text.contains("done"));

    // 6. POST /v1/invalidate
    let inv_resp: serde_json::Value = client
        .post(format!("{base}/v1/invalidate"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(inv_resp["invalidated"].as_u64().is_some());

    handle.shutdown();
}
