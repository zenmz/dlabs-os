#![allow(clippy::unwrap_used)]

use dlabs_supervisor::{
    BackoffPolicy, ChildProcess, CrashLoopPolicy, HealthCheck, ProcessSpec, raise_file_limit,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
fn test_backoff_calculation() {
    let mut policy =
        BackoffPolicy::new(Duration::from_millis(100), Duration::from_millis(800), 2.0);

    assert_eq!(policy.next_delay(), Duration::from_millis(100));
    assert_eq!(policy.next_delay(), Duration::from_millis(200));
    assert_eq!(policy.next_delay(), Duration::from_millis(400));
    assert_eq!(policy.next_delay(), Duration::from_millis(800));
    // Caps at max
    assert_eq!(policy.next_delay(), Duration::from_millis(800));

    policy.reset();
    assert_eq!(policy.next_delay(), Duration::from_millis(100));
}

#[test]
fn test_crashloop_detection() {
    let mut policy = CrashLoopPolicy::new(3, Duration::from_secs(10));
    let start = Instant::now();

    assert!(!policy.record_failure(start));
    assert!(!policy.record_failure(start + Duration::from_secs(1)));
    assert!(!policy.record_failure(start + Duration::from_secs(2)));
    // 4th failure in 10s breaches limit of 3
    assert!(policy.record_failure(start + Duration::from_secs(3)));
    assert!(policy.is_in_crashloop(start + Duration::from_secs(3)));

    // Prunes outside 10s window
    let later = start + Duration::from_secs(15);
    assert!(!policy.is_in_crashloop(later));

    policy.reset();
    assert_eq!(policy.failure_count(later), 0);
}

#[tokio::test]
async fn test_health_tcp_check() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();

    let probe = HealthCheck::tcp(&addr, Duration::from_millis(500));
    assert!(probe.check().await.is_ok());

    // Drop listener -> connect should fail
    drop(listener);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(probe.check().await.is_err());
}

#[tokio::test]
async fn test_health_http_check() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{port}/healthz");

    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 1024];
            let _ = socket.read(&mut buf).await;
            let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
            let _ = socket.write_all(resp.as_bytes()).await;
            let _ = socket.flush().await;
        }
    });

    let probe = HealthCheck::http(&url, Duration::from_millis(1000));
    let res = probe.check().await;
    assert!(res.is_ok(), "Expected probe check OK, got {:?}", res);

    let bad_probe = HealthCheck::http("http://127.0.0.1:1/healthz", Duration::from_millis(100));
    assert!(bad_probe.check().await.is_err());
}

#[test]
fn test_raise_nofile_limit() {
    let res = raise_file_limit();
    assert!(res.is_ok());
    let (old_lim, new_lim) = res.unwrap();
    #[cfg(unix)]
    {
        assert!(new_lim >= old_lim);
    }
    #[cfg(not(unix))]
    {
        let _ = (old_lim, new_lim);
    }
}

#[tokio::test]
async fn test_child_process_start_and_graceful_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let out_path = tmp.path().join("out.log");
    let err_path = tmp.path().join("err.log");

    #[cfg(unix)]
    let (program, args) = ("sleep", vec!["5".to_string()]);
    #[cfg(windows)]
    let (program, args) = ("timeout", vec!["/t".to_string(), "5".to_string()]);

    let spec = ProcessSpec {
        name: "test-proc".to_string(),
        program: PathBuf::from(program),
        args,
        env: HashMap::new(),
        cwd: tmp.path().to_path_buf(),
        stdout_path: Some(out_path.clone()),
        stderr_path: Some(err_path.clone()),
    };

    let mut proc = ChildProcess::spawn(&spec).unwrap();
    assert!(proc.is_alive());

    // Stop gracefully with 1 second timeout
    let forced = proc.stop(Duration::from_secs(1)).await.unwrap();
    assert!(!forced);
    assert!(!proc.is_alive());
}

#[tokio::test]
async fn test_child_process_stop_timeout_escalation() {
    #[cfg(unix)]
    {
        let tmp = tempfile::tempdir().unwrap();
        let ready_file = tmp.path().join("ready.txt");
        // Process that explicitly ignores SIGTERM, writes ready file, and sleeps
        let spec = ProcessSpec {
            name: "stubborn-proc".to_string(),
            program: PathBuf::from("python3"),
            args: vec![
                "-c".to_string(),
                format!(
                    "import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); open('{}', 'w').write('ok'); time.sleep(10)",
                    ready_file.display()
                ),
            ],
            env: HashMap::new(),
            cwd: tmp.path().to_path_buf(),
            stdout_path: None,
            stderr_path: None,
        };

        let mut proc = ChildProcess::spawn(&spec).unwrap();

        // Wait until Python signals ready (meaning signal handler is installed)
        let mut ready = false;
        for _ in 0..50 {
            if ready_file.exists() {
                ready = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(ready, "Stubborn child process failed to start in time");
        assert!(proc.is_alive());

        // Stop with short timeout (100ms) -> should force kill
        let forced = proc.stop(Duration::from_millis(100)).await.unwrap();
        assert!(forced);
        assert!(!proc.is_alive());
    }
}
