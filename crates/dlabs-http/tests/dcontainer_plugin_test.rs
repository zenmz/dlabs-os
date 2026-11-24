#![allow(clippy::unwrap_used, clippy::expect_used, unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;

use dlabs_legacy::{LegacyForwarder, OwnershipMap};
use dlabs_plugin_host::permissions::{PackagePermissions, ProcessArgs, ProcessPermission};
use dlabs_plugin_host::{CompileCache, HostEngine, PackageLimits, PluginHostManager};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

const DCONTAINER_WASM: &[u8] =
    include_bytes!("../../../plugins/DContainer/server/backend.wasm");

static TEST_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct MockDockerGuard {
    mock_dir: PathBuf,
    old_path: Option<std::ffi::OsString>,
}

impl Drop for MockDockerGuard {
    fn drop(&mut self) {
        unsafe {
            if let Some(old) = &self.old_path {
                std::env::set_var("PATH", old);
            }
            std::env::remove_var("DLABS_FORCE_MISSING_BINARY");
        }
        let _ = std::fs::remove_dir_all(&self.mock_dir);
    }
}

fn set_mock_docker(script_content: &str) -> MockDockerGuard {
    let mock_dir = std::env::temp_dir().join(format!("dlabs_mock_docker_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&mock_dir);
    let docker_path = mock_dir.join("docker");

    let wrapper = format!("#!/bin/sh\n{script_content}\n");
    std::fs::write(&docker_path, wrapper).expect("write mock script");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&docker_path, std::fs::Permissions::from_mode(0o755))
            .expect("set permissions");
    }

    let old_path = std::env::var_os("PATH");
    let mut new_path = mock_dir.as_os_str().to_os_string();
    if let Some(old) = &old_path {
        new_path.push(":");
        new_path.push(old);
    }
    unsafe {
        std::env::set_var("PATH", new_path);
    }

    MockDockerGuard {
        mock_dir,
        old_path,
    }
}

async fn setup_dcontainer_app() -> (axum::Router, tempfile::TempDir) {
    let temp_dir = tempfile::tempdir().expect("create tempdir");
    let workspace_root = temp_dir.path().to_path_buf();

    // Setup host engine and plugin manager with isolated packages dir
    let engine = Arc::new(HostEngine::new().expect("create host engine"));
    let cache = Arc::new(CompileCache::new(workspace_root.join("cache")));
    let services = dlabs_plugin_host::PluginHostServices {
        base_packages_dir: workspace_root.join("packages"),
        ..Default::default()
    };
    let manager = Arc::new(PluginHostManager::with_services(
        engine,
        cache,
        Arc::new(services),
    ));

    // Define DContainer permissions
    let mut perms = PackagePermissions::default();
    perms.process.push(ProcessPermission {
        program: "docker".to_string(),
        args: ProcessArgs::Any,
    });

    // Load DContainer package component
    manager
        .load_package_with_options(
            "dcontainer",
            "0.1.0",
            DCONTAINER_WASM,
            Some(PackageLimits::default()),
            Some(perms),
            None,
        )
        .await
        .expect("load dcontainer package");

    // Strangler proxy ownership mapping
    let ownership_content =
        std::fs::read_to_string("crates/dlabs-legacy/ownership.toml").unwrap_or_else(|_| {
            std::fs::read_to_string("../../crates/dlabs-legacy/ownership.toml").unwrap_or_default()
        });
    let ownership = Arc::new(OwnershipMap::from_toml_str(&ownership_content).unwrap_or_default());
    let forwarder = Arc::new(LegacyForwarder::new(8000));

    let state = dlabs_http::router::AppState::new(forwarder, ownership, 8000, Vec::new())
        .with_workspace_root(workspace_root.clone())
        .with_plugin_manager(manager);

    let app = dlabs_http::router::create_app(state);
    (app, temp_dir)
}

#[tokio::test]
async fn test_daftar_container_membawa_label_compose_walau_label_lain_mengandung_koma() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
cat <<'EOF'
{"id":"abc123","name":"plane-app-proxy-1","image":"makeplane/plane-proxy:v1.4.3","state":"running","status":"Up 4 hours","ports":"0.0.0.0:8085->80/tcp","created":"2026-11-18 14:27:51 +0700 WIB","project":"plane-app","service":"proxy","workdir":"/Users/tester/plane-app"}

{"bukan":"container"}
EOF
exit 0
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    let containers = body["containers"].as_array().expect("containers array");
    assert_eq!(containers.len(), 1);
    assert_eq!(containers[0]["project"], "plane-app");
    assert_eq!(containers[0]["service"], "proxy");
    assert_eq!(containers[0]["name"], "plane-app-proxy-1");
}

#[tokio::test]
async fn test_cli_docker_tidak_ada_memberi_503() {
    let _lock = TEST_MUTEX.lock().await;

    let _guard = set_mock_docker("exit 0");
    unsafe {
        std::env::set_var("DLABS_FORCE_MISSING_BINARY", "docker");
    }

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 503);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["key"], "dcontainer::errors.docker_missing");
}

#[tokio::test]
async fn test_engine_mati_dibedakan_dari_galat_lain() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
echo "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?" >&2
exit 1
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 503);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["key"], "dcontainer::errors.daemon_unreachable");
}

#[tokio::test]
async fn test_container_yang_tidak_ada_memberi_404() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
echo "Error response from daemon: No such container: hilang" >&2
exit 1
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers/hilang/logs")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 404);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["key"], "dcontainer::errors.not_found");
    assert_eq!(body["params"]["id"], "hilang");
}

#[tokio::test]
async fn test_id_yang_bisa_terbaca_sebagai_opsi_cli_ditolak_tanpa_menjalankan_docker() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
echo "SHOULD NOT RUN" >&2
exit 99
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers/-rm")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 422);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["key"], "dcontainer::errors.invalid_id");
}

#[tokio::test]
async fn test_log_stdout_dan_stderr_digabung_urut_waktu() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
printf "2026-11-20T06:50:54.964Z keluar-pertama\n2026-11-20T06:50:56Z keluar-ketiga\n"
printf "2026-11-20T06:50:55.5Z galat-kedua\n" >&2
exit 0
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers/web/logs?tail=999999")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["tail"], 5000);
    assert_eq!(
        body["logs"],
        "2026-11-20T06:50:54.964Z keluar-pertama\n2026-11-20T06:50:55.5Z galat-kedua\n2026-11-20T06:50:56Z keluar-ketiga"
    );
}

#[tokio::test]
async fn test_detail_container_inspect() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
cat <<'EOF'
[
  {
    "Id": "c1234567890",
    "Name": "/my-app-web",
    "Path": "nginx",
    "Args": ["-g", "daemon off;"],
    "Config": {
      "Image": "nginx:alpine",
      "Labels": {
        "com.docker.compose.project": "myapp",
        "com.docker.compose.service": "web",
        "com.docker.compose.project.working_dir": "/apps/myapp"
      }
    },
    "State": {
      "Status": "running",
      "ExitCode": 0,
      "StartedAt": "2026-11-20T01:00:00Z"
    },
    "NetworkSettings": {
      "Networks": {
        "myapp_default": { "IPAddress": "172.20.0.2" }
      }
    },
    "Mounts": [
      { "Type": "bind", "Source": "/var/www", "Destination": "/usr/share/nginx/html" }
    ]
  }
]
EOF
exit 0
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/containers/web")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["container"]["id"], "c1234567890");
    assert_eq!(body["container"]["name"], "my-app-web");
    assert_eq!(body["container"]["command"], "nginx -g daemon off;");
    assert_eq!(body["container"]["project"], "myapp");
    assert_eq!(body["container"]["service"], "web");
    assert_eq!(body["container"]["state"], "running");
    assert_eq!(body["container"]["networks"][0]["name"], "myapp_default");
    assert_eq!(
        body["container"]["mounts"][0]["destination"],
        "/usr/share/nginx/html"
    );
}

#[tokio::test]
async fn test_stats_mengembalikan_peta_metrik_container() {
    let _lock = TEST_MUTEX.lock().await;

    let mock_script = r#"
cat <<'EOF'
{"ID":"c123","CPUPerc":"0.50%","MemUsage":"45MiB / 2GiB","MemPerc":"2.25%","NetIO":"1.2MB / 500KB","BlockIO":"0B / 0B","PIDs":"12"}
EOF
exit 0
"#;
    let _guard = set_mock_docker(mock_script);

    let (app, _temp) = setup_dcontainer_app().await;

    let req = axum::http::Request::builder()
        .method("GET")
        .uri("/api/plugins/dcontainer/stats")
        .header("host", "localhost:8000")
        .header("accept", "application/json")
        .body(axum::body::Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);

    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();

    assert_eq!(body["stats"]["c123"]["cpu"], "0.50%");
    assert_eq!(body["stats"]["c123"]["mem"], "45MiB / 2GiB");
    assert_eq!(body["stats"]["c123"]["mem_percent"], "2.25%");
}
