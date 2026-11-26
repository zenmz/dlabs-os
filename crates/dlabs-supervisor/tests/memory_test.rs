#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_supervisor::memory::DEFAULT_MEMORY_INTERVAL;
use dlabs_supervisor::{from_manifest, Origin, Unit};
use std::path::Path;
use std::time::Duration;

fn one_unit(json: &str) -> Unit {
    let root = Path::new("/tmp/root");
    let mut units = from_manifest(root, &root.join("daemons/m/manifest.json"), Origin::Core, json.as_bytes());
    assert_eq!(units.len(), 1);
    units.remove(0)
}

#[test]
fn memory_max_defaults_and_parses() {
    let u = one_unit(r#"{"slug":"m","daemon":{"program":["x"]}}"#);
    assert_eq!(u.memory_max, 0);
    assert_eq!(u.memory_interval, DEFAULT_MEMORY_INTERVAL);

    let u = one_unit(r#"{"slug":"m","daemon":{"program":["x"],"memory_max":"1GB","memory_interval":"2s"}}"#);
    assert!(u.broken.is_none(), "{:?}", u.broken);
    assert_eq!(u.memory_max, 1 << 30);
    assert_eq!(u.memory_interval, Duration::from_secs(2));

    let u = one_unit(r#"{"slug":"m","daemon":{"program":["x"],"memory_max":2048}}"#);
    assert_eq!(u.memory_max, 2048);
}

#[test]
fn unreadable_memory_max_breaks_the_unit() {
    // A typo that quietly meant "no ceiling" would leave the leak it was written for unguarded.
    for wrong in [r#""banyak""#, r#""0MB""#, "-5", "0"] {
        let u = one_unit(&format!(r#"{{"slug":"m","daemon":{{"program":["x"],"memory_max":{wrong}}}}}"#));
        assert!(u.broken.is_some(), "memory_max {wrong} must make the unit broken");
    }
}

#[test]
fn memory_max_is_outside_the_fingerprint() {
    let a = one_unit(r#"{"slug":"m","daemon":{"program":["x"]}}"#);
    let b = one_unit(r#"{"slug":"m","daemon":{"program":["x"],"memory_max":"1GB"}}"#);
    assert_eq!(a.fingerprint(), b.fingerprint(), "a new ceiling must not restart a healthy process");
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod runner {
    use dlabs_supervisor::SupervisorManager;
    use serde_json::json;
    use std::collections::HashSet;
    use std::path::Path;
    use std::time::Duration;
    use tempfile::tempdir;

    fn write_manifest(root: &Path, daemon: serde_json::Value) {
        let dir = root.join("daemons").join("gembung");
        std::fs::create_dir_all(&dir).expect("create daemon dir");
        let manifest = json!({ "slug": "gembung", "daemon": daemon });
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).expect("write manifest");
    }

    fn sleeper(memory_max: Option<&str>) -> serde_json::Value {
        let mut d = json!({
            "cwd": "{ROOT}",
            "program": ["/bin/sleep", "60"],
            "restart": "never",
            "memory_interval": "1s",
        });
        if let Some(max) = memory_max {
            d["memory_max"] = json!(max);
        }
        d
    }

    #[tokio::test]
    async fn unit_above_memory_max_is_restarted_even_under_restart_never() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        write_manifest(&root, sleeper(Some("1KB")));

        let mgr = SupervisorManager::new(root.clone(), Vec::new(), root.join("logs"), HashSet::new());
        mgr.load().await.expect("load");
        let first_pid = mgr.summary("gembung").await.and_then(|s| s.pid).expect("started");

        tokio::time::sleep(Duration::from_secs(4)).await;
        let s = mgr.summary("gembung").await.expect("summary");
        mgr.shutdown().await;

        assert!(s.restart >= 1, "a unit kept above memory_max must be restarted: {s:?}");
        assert_ne!(s.pid, Some(first_pid), "the process must be a new one");
        assert_eq!(s.memori_maks, Some(1024));
    }

    #[tokio::test]
    async fn unit_under_a_loose_memory_max_keeps_running_and_reports_footprint() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        write_manifest(&root, sleeper(Some("100GB")));

        let mgr = SupervisorManager::new(root.clone(), Vec::new(), root.join("logs"), HashSet::new());
        mgr.load().await.expect("load");
        let first_pid = mgr.summary("gembung").await.and_then(|s| s.pid).expect("started");

        tokio::time::sleep(Duration::from_secs(4)).await;
        let s = mgr.summary("gembung").await.expect("summary");
        mgr.shutdown().await;

        assert_eq!(s.restart, 0, "{s:?}");
        assert_eq!(s.pid, Some(first_pid));
        assert!(s.memori_byte.is_some_and(|b| b > 0), "footprint must be reported: {s:?}");
    }

    #[tokio::test]
    async fn reload_applies_a_new_memory_max_without_restarting() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().to_path_buf();
        write_manifest(&root, sleeper(None));

        let mgr = SupervisorManager::new(root.clone(), Vec::new(), root.join("logs"), HashSet::new());
        mgr.load().await.expect("load");
        let before = mgr.summary("gembung").await.expect("summary");
        assert_eq!(before.memori_maks, None);

        write_manifest(&root, sleeper(Some("100GB")));
        mgr.load().await.expect("reload");
        let after = mgr.summary("gembung").await.expect("summary");
        mgr.shutdown().await;

        assert_eq!(after.pid, before.pid, "a memory_max change must not restart the process");
        assert_eq!(after.memori_maks, Some(100 << 30));
    }
}
