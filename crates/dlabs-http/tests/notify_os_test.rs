//! OS notification bridge routes: presence, status, direct send and ringtone stop (upstream `notifyd`).

use axum::http::StatusCode;
use dlabs_http::os_notify::{self, OsNotice, OsNotifier, OsStatus};
use serde_json::{Value, json};
use std::sync::Mutex;

struct Recorder {
    notices: Mutex<Vec<String>>,
    rings: Mutex<u32>,
    stopped: Mutex<u32>,
}

impl OsNotifier for Recorder {
    fn status(&self) -> OsStatus {
        OsStatus {
            daemon_running: true,
            os: "test".to_string(),
            driver: Some("recorder".to_string()),
            available: true,
            last_error: None,
        }
    }

    fn send(&self, notice: &OsNotice) -> bool {
        self.notices.lock().unwrap().push(format!("{}|{}", notice.title, notice.body.clone().unwrap_or_default()));
        if notice.is_call {
            *self.rings.lock().unwrap() += 1;
        }
        true
    }

    fn chime(&self) {}

    fn ring(&self) {
        *self.rings.lock().unwrap() += 1;
    }

    fn stop_ringtone(&self) {
        *self.stopped.lock().unwrap() += 1;
    }
}

static RECORDER: Mutex<Option<&'static Recorder>> = Mutex::new(None);

fn recorder() -> &'static Recorder {
    static REC: std::sync::OnceLock<Recorder> = std::sync::OnceLock::new();
    REC.get_or_init(|| Recorder {
        notices: Mutex::new(Vec::new()),
        rings: Mutex::new(0),
        stopped: Mutex::new(0),
    })
}

async fn spawn_app() -> String {
    os_notify::install(std::sync::Arc::new(RecorderProxy));
    let db = dlabs_db::TestDatabase::create("", None).await.unwrap();
    dlabs_db::migrate(db.pool()).await.unwrap();
    let app = dlabs_http::router::create_app(dlabs_http::router::AppState::new().with_db_pool(db.pool().clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = dlabs_http::run_server(listener, app).await;
        drop(db);
    });
    base_url
}

/// Forwards to the process-wide recorder, because `install` accepts one notifier for the whole test binary.
struct RecorderProxy;

impl OsNotifier for RecorderProxy {
    fn status(&self) -> OsStatus {
        recorder().status()
    }

    fn send(&self, notice: &OsNotice) -> bool {
        recorder().send(notice)
    }

    fn chime(&self) {
        recorder().chime();
    }

    fn ring(&self) {
        recorder().ring();
    }

    fn stop_ringtone(&self) {
        recorder().stop_ringtone();
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

#[tokio::test]
async fn the_os_bridge_reports_presence_status_and_sends_a_banner() {
    let base_url = spawn_app().await;
    let _ = &RECORDER;

    let resp = client()
        .post(format!("{base_url}/api/sdk/v1/notifications/presence"))
        .header("x-requested-with", "XMLHttpRequest")
        .json(&json!({ "focused": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(!os_notify::browser_focused());

    let status: Value = client()
        .get(format!("{base_url}/api/sdk/v1/notifications/os-status"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["daemon_running"], true);
    assert_eq!(status["driver"], "recorder");

    let sent: Value = client()
        .post(format!("{base_url}/api/sdk/v1/notifications/os-send"))
        .header("x-requested-with", "XMLHttpRequest")
        .json(&json!({ "title": "Incoming DChat call", "body": "Incoming video call", "is_call": true }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sent["ok"], true);
    assert_eq!(
        recorder().notices.lock().unwrap().last().unwrap(),
        "Incoming DChat call|Incoming video call"
    );

    let resp = client()
        .post(format!("{base_url}/api/sdk/v1/notifications/ringtone-stop"))
        .header("x-requested-with", "XMLHttpRequest")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(*recorder().stopped.lock().unwrap(), 1);
}

#[tokio::test]
async fn os_send_validates_the_title() {
    let base_url = spawn_app().await;
    let resp = client()
        .post(format!("{base_url}/api/sdk/v1/notifications/os-send"))
        .header("x-requested-with", "XMLHttpRequest")
        .json(&json!({ "body": "no title" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
