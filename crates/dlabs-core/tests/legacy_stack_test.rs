#![allow(clippy::unwrap_used)]

use dlabs_config::{PortLayout, Profile};
use dlabs_core::{CoreError, LegacyStack};
use std::fs;

#[test]
fn test_resolve_php_binary() {
    let php = LegacyStack::resolve_php_binary();
    assert!(!php.as_os_str().is_empty());
}

#[tokio::test]
async fn test_legacy_stack_missing_artisan_returns_error() {
    let tmp = tempfile::tempdir().unwrap();
    let ports = PortLayout::for_profile(Profile::Dev);
    let log_dir = tmp.path().join("logs");

    let mut stack = LegacyStack::new(tmp.path().to_path_buf(), ports, log_dir);
    let res = stack.start().await;

    assert!(matches!(res, Err(CoreError::SidecarStart(..))));
}

#[cfg(unix)]
#[tokio::test]
async fn test_mock_legacy_stack_lifecycle_and_order() {
    let tmp = tempfile::tempdir().unwrap();
    let legacy_dir = tmp.path().join("mock-legacy");
    fs::create_dir_all(&legacy_dir).unwrap();

    let log_dir = tmp.path().join("logs");
    fs::create_dir_all(&log_dir).unwrap();

    let ports = PortLayout {
        core: 19758,
        legacy: 19760,
        realtime: 19081,
        p2p: 19040,
        metrics: 19030,
        pty: 19031,
        runner: 19034,
        ai_chat: 19037,
        code_server: 19050,
    };

    // Create a mock mock-php executable that spins up mini servers based on command
    let mock_php = legacy_dir.join("mock-php");
    let script = r#"#!/usr/bin/env python3
import sys, time, signal, socket
from http.server import HTTPServer, BaseHTTPRequestHandler
import threading

class HealthHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"OK")
    def log_message(self, format, *args):
        return

cmd = " ".join(sys.argv)

if "octane:start" in cmd:
    # Bind legacy HTTP port
    server = HTTPServer(('127.0.0.1', 19760), HealthHandler)
    server.serve_forever()

elif "reverb:start" in cmd:
    # Bind realtime TCP socket
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(('127.0.0.1', 19081))
    s.listen(1)
    while True:
        try:
            conn, _ = s.accept()
            conn.close()
        except:
            break

elif "drunnerd" in cmd or "serve" in cmd:
    # Bind runner TCP socket
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(('127.0.0.1', 19034))
    s.listen(1)
    while True:
        try:
            conn, _ = s.accept()
            conn.close()
        except:
            break

else:
    # queue:work or p2p:listen long running worker
    while True:
        time.sleep(1)
"#;

    fs::write(&mock_php, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&mock_php).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&mock_php, perms).unwrap();
    }

    // Touch artisan
    fs::write(legacy_dir.join("artisan"), "artisan").unwrap();

    // Create mock drunnerd
    let drunner_dir = legacy_dir.join("storage").join("daemons").join("drunner");
    fs::create_dir_all(&drunner_dir).unwrap();
    let mock_drunner = drunner_dir.join("drunnerd");
    fs::copy(&mock_php, &mock_drunner).unwrap();

    // Create stack and override php_binary to mock_php
    let mut stack =
        LegacyStack::new(legacy_dir.clone(), ports, log_dir).with_php_binary(mock_php.clone());

    // Start all sidecars
    let res = stack.start().await;
    assert!(res.is_ok(), "Expected stack to start cleanly: {res:?}");

    assert_eq!(stack.sidecars().len(), 5);
    assert_eq!(stack.sidecars()[0].name, "octane");
    assert_eq!(stack.sidecars()[1].name, "queue");
    assert_eq!(stack.sidecars()[2].name, "reverb");
    assert_eq!(stack.sidecars()[3].name, "p2p-listen");
    assert_eq!(stack.sidecars()[4].name, "drunnerd");

    // Check all healthy
    assert!(stack.check_all_healthy().await);

    // Stop all sidecars
    let stop_res = stack.stop().await;
    assert!(stop_res.is_ok());
    assert_eq!(stack.sidecars().len(), 0);
}
