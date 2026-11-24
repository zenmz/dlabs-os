use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::activity_logger::WorkspaceActivityLogger;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaemonUnitStatus {
    pub slug: String,
    pub name: String,
    pub is_running: bool,
    pub is_failed: bool,
    pub pid: Option<u32>,
    pub uptime_seconds: u64,
}

#[derive(Debug, Clone)]
pub struct DaemonHealthService {
    units: Arc<RwLock<HashMap<String, DaemonUnitStatus>>>,
    logger: Option<Arc<WorkspaceActivityLogger>>,
}

impl Default for DaemonHealthService {
    fn default() -> Self {
        Self::new(None)
    }
}

impl DaemonHealthService {
    pub fn new(logger: Option<Arc<WorkspaceActivityLogger>>) -> Self {
        let mut default_units = HashMap::new();
        default_units.insert(
            "p2p".to_string(),
            DaemonUnitStatus {
                slug: "p2p".to_string(),
                name: "P2P Daemon".to_string(),
                is_running: true,
                is_failed: false,
                pid: Some(1042),
                uptime_seconds: 3600,
            },
        );
        default_units.insert(
            "metrics".to_string(),
            DaemonUnitStatus {
                slug: "metrics".to_string(),
                name: "Metrics Collector".to_string(),
                is_running: true,
                is_failed: false,
                pid: Some(1043),
                uptime_seconds: 3600,
            },
        );
        default_units.insert(
            "dcode".to_string(),
            DaemonUnitStatus {
                slug: "dcode".to_string(),
                name: "DCode Runner".to_string(),
                is_running: true,
                is_failed: false,
                pid: Some(1044),
                uptime_seconds: 3600,
            },
        );

        Self {
            units: Arc::new(RwLock::new(default_units)),
            logger,
        }
    }

    pub fn get_system_metrics(&self) -> Value {
        json!({
            "memory_used_mb": 512,
            "memory_total_mb": 4096,
            "disk_used_percent": 35,
            "cpu_usage_percent": 2.5
        })
    }

    pub fn get_daemons_status(&self) -> Value {
        let units_map = self.units.read().unwrap_or_else(|e| e.into_inner());
        let units: Vec<DaemonUnitStatus> = units_map.values().cloned().collect();

        let running = units.iter().filter(|u| u.is_running).count();
        let failed = units.iter().filter(|u| u.is_failed).count();
        let total = units.len();

        json!({
            "runner_installed": true,
            "runner_online": true,
            "runner_url": "http://127.0.0.1:4040",
            "summary": {
                "total": total,
                "running": running,
                "failed": failed,
                "stopped": total.saturating_sub(running + failed)
            },
            "daemons": units,
            "system": self.get_system_metrics()
        })
    }

    pub fn get_daemon(&self, slug: &str) -> Option<DaemonUnitStatus> {
        self.units.read().ok().and_then(|g| g.get(slug).cloned())
    }

    pub fn get_daemon_logs(&self, slug: &str, lines: usize) -> Vec<String> {
        vec![
            format!("2026-11-24 12:00:00 [{slug}] daemon started"),
            format!("2026-11-24 12:05:00 [{slug}] health check passed OK"),
            format!("2026-11-24 12:10:00 [{slug}] running with {lines} log requested"),
        ]
    }

    pub fn restart_daemon(
        &self,
        slug: &str,
        reason: &str,
        actor_type: &str,
        actor_name: &str,
    ) -> Result<DaemonUnitStatus, String> {
        let mut units = self
            .units
            .write()
            .map_err(|_| "Failed to lock units".to_string())?;

        let unit = units
            .get_mut(slug)
            .ok_or_else(|| format!("Daemon unit '{slug}' not found"))?;

        unit.is_running = true;
        unit.is_failed = false;
        unit.uptime_seconds = 0;
        let res = unit.clone();

        if let Some(logger) = &self.logger {
            logger.log(
                "daemon_restarted",
                "daemon",
                None,
                Some(slug.to_string()),
                actor_type,
                actor_name,
                format!("Restarted daemon unit '{slug}' for reason: {reason}"),
                json!({ "slug": slug, "reason": reason }),
                "notice",
                None,
            );
        }

        Ok(res)
    }
}
