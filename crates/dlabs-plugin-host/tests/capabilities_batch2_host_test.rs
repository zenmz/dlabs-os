#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::field_reassign_with_default
)]

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::timeout;
use std::time::Duration;

use dlabs_db::TestDatabase;
use dlabs_events::EventBus;
use dlabs_jobs::{init_jobs_table, JobQueue};
use dlabs_plugin_host::capabilities::bus::{bus_enqueue, bus_publish};
use dlabs_plugin_host::capabilities::process::{BinaryFinder, process_run};
use dlabs_plugin_host::capabilities::realtime::realtime_publish;
use dlabs_plugin_host::permissions::{PackagePermissions, ProcessArgs, ProcessPermission};
use dlabs_realtime::{Broadcaster, RealtimeConfig, RealtimeState};

#[tokio::test]
async fn test_process_binary_finder_and_execution() {
    assert!(BinaryFinder::on_path("git").is_some());
    assert!(BinaryFinder::on_path("definitely-nonexistent-binary-xyz").is_none());
    assert!(BinaryFinder::on_path("../escaping/binary").is_none());

    let output = process_run(
        "git",
        &["--version".to_string()],
        None,
        Duration::from_secs(10),
    )
    .await
    .unwrap();

    assert_eq!(output.exit_code, 0);
    assert!(output.stdout.contains("git version"));
}

#[test]
fn test_process_permission_policy() {
    let mut perms = PackagePermissions::default();
    perms.process = vec![
        ProcessPermission {
            program: "git".to_string(),
            args: ProcessArgs::List(vec!["status".to_string(), "log".to_string()]),
        },
        ProcessPermission {
            program: "docker".to_string(),
            args: ProcessArgs::Any,
        },
    ];

    // Allowed program and allowed args
    assert!(perms.check_process("git", &["status".to_string()]).is_ok());
    assert!(perms.check_process("git", &["log".to_string()]).is_ok());

    // Disallowed arg
    let err_arg = perms
        .check_process("git", &["push".to_string()])
        .unwrap_err();
    assert_eq!(err_arg, "permission-denied: process:git:args");

    // Any args allowed
    assert!(perms.check_process("docker", &["ps".to_string()]).is_ok());
    assert!(
        perms
            .check_process("docker", &["run".to_string(), "ubuntu".to_string()])
            .is_ok()
    );

    // Disallowed program
    let err_prog = perms.check_process("sh", &["-c".to_string()]).unwrap_err();
    assert_eq!(err_prog, "permission-denied: process:sh");
}

#[tokio::test]
async fn test_http_client_execution_and_policy() {
    let mut perms = PackagePermissions::default();
    perms.http.insert("127.0.0.1".to_string());
    perms.http.insert("api.github.com:443".to_string());

    assert!(perms.check_http("127.0.0.1", 80).is_ok());
    assert!(perms.check_http("127.0.0.1", 3000).is_ok());
    assert!(perms.check_http("api.github.com", 443).is_ok());

    let denied = perms.check_http("evil.com", 80).unwrap_err();
    assert_eq!(denied, "permission-denied: http-client:evil.com");
}


#[tokio::test]
async fn test_http_client_does_not_follow_redirects() {
    let allowed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let allowed_addr = allowed.local_addr().unwrap();
    let denied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let denied_addr = denied.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut stream, _) = allowed.accept().await.unwrap();
        let mut request = [0; 1024];
        let _ = stream.read(&mut request).await.unwrap();
        stream
            .write_all(
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://{denied_addr}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
    });

    let response = dlabs_plugin_host::capabilities::http_client::http_send(
        &reqwest::Client::new(),
        "GET",
        &format!("http://{allowed_addr}/"),
        &[],
        None,
        Duration::from_secs(2),
    )
    .await
    .unwrap();

    assert_eq!(response.status, 302);
    assert!(timeout(Duration::from_millis(100), denied.accept())
        .await
        .is_err());
    server.await.unwrap();
}
#[tokio::test]
async fn test_realtime_channel_policy_and_publish() {
    let mut perms = PackagePermissions::default();
    perms.realtime.insert("custom-alerts".to_string());

    // Package-owned channels are always allowed
    assert!(
        perms
            .check_realtime("my-plugin", "plugin:my-plugin")
            .is_ok()
    );
    assert!(
        perms
            .check_realtime("my-plugin", "plugin:my-plugin:chat")
            .is_ok()
    );
    assert!(
        perms
            .check_realtime("my-plugin", "my-plugin:updates")
            .is_ok()
    );

    // Allowed custom channel
    assert!(perms.check_realtime("my-plugin", "custom-alerts").is_ok());

    // Denied other package channel
    let denied = perms
        .check_realtime("my-plugin", "plugin:other-plugin:events")
        .unwrap_err();
    assert_eq!(
        denied,
        "permission-denied: realtime:plugin:other-plugin:events"
    );

    let broadcaster = Broadcaster::new(RealtimeState::new(RealtimeConfig::default()));
    let res = realtime_publish(
        &broadcaster,
        "plugin:my-plugin:chat",
        "message",
        "{\"hello\":\"world\"}",
    )
    .await;
    assert!(res.is_ok());
}

#[tokio::test]
async fn test_bus_publish_and_enqueue() {
    let mut perms = PackagePermissions::default();
    assert!(perms.check_bus().is_ok());

    perms.bus = false;
    assert_eq!(perms.check_bus().unwrap_err(), "permission-denied: bus");

    let event_bus = EventBus::default();
    let res = bus_publish(&event_bus, "my-plugin", "user.created", "{\"id\":1}").await;
    assert!(res.is_ok());

    let job_id = bus_enqueue(None, "my-plugin", "sync-data", "{}", Some(30))
        .await
        .unwrap();
    assert!(!job_id.is_empty());
}

#[tokio::test]
async fn test_bus_enqueue_namespaces_unique_keys_per_package() {
    let db = TestDatabase::create("", None).await.unwrap();
    init_jobs_table(db.pool()).await.unwrap();
    let queue = JobQueue::new(db.pool().clone());
    let payload = r#"{"_unique_key":"sync","peer":"node-1"}"#;

    let first = bus_enqueue(Some(&queue), "alpha", "sync", payload, None)
        .await
        .unwrap();
    let duplicate = bus_enqueue(Some(&queue), "alpha", "sync", payload, None)
        .await
        .unwrap();
    assert_eq!(first, duplicate, "same package and key deduplicates");

    let other = bus_enqueue(Some(&queue), "beta", "sync", payload, None)
        .await
        .unwrap();
    assert_ne!(first, other, "a different package must not be suppressed");

    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT job_type, unique_key FROM core_jobs ORDER BY id")
            .fetch_all(db.pool().inner())
            .await
            .unwrap();
    assert_eq!(
        rows,
        vec![
            ("alpha.sync".to_string(), "alpha:sync".to_string()),
            ("beta.sync".to_string(), "beta:sync".to_string()),
        ]
    );
}
