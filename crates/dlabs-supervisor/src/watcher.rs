//! Unit watcher managing individual child process lifecycle, status, and health.

use crate::error::SupervisorError;
use crate::process::{ChildProcess, ProcessSpec};
use crate::unit::{RunResult, Unit, UnitKind, UnitSummary};
use chrono::{DateTime, Utc};
use std::path::{Path, PathBuf};
use std::time::Instant;
use tokio::process::Command;
use tracing::{debug, error, info, warn};

/// Live status of a supervised unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitStatus {
    Running,
    Stopped,
    Failed,
    Crashloop,
    Building,
    Broken,
}

impl UnitStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            UnitStatus::Running => "running",
            UnitStatus::Stopped => "stopped",
            UnitStatus::Failed => "failed",
            UnitStatus::Crashloop => "crashloop",
            UnitStatus::Building => "building",
            UnitStatus::Broken => "broken",
        }
    }
}

/// Runtime watcher managing a single unit.
#[derive(Debug)]
pub struct Watcher {
    pub unit: Unit,
    pub status: UnitStatus,
    pub child: Option<ChildProcess>,
    pub pid: Option<u32>,
    pub start_time: Option<Instant>,
    pub restart_count: u32,
    pub last_reason: Option<String>,
    pub health_status: Option<String>,
    pub health_failures: u32,
    pub last_run: Option<RunResult>,
    pub next_run: Option<DateTime<Utc>>,
    pub history: Vec<RunResult>,
    pub stdout_path: PathBuf,
    pub stderr_path: PathBuf,
}

impl Watcher {
    /// Creates a new Watcher for the given unit.
    pub fn new(unit: Unit, log_dir: &Path) -> Self {
        let slug = &unit.slug;
        let stdout_path = log_dir.join(format!("{slug}.log"));
        let stderr_path = log_dir.join(format!("{slug}-error.log"));

        let status = if unit.broken.is_some() {
            UnitStatus::Broken
        } else {
            UnitStatus::Stopped
        };

        Self {
            unit,
            status,
            child: None,
            pid: None,
            start_time: None,
            restart_count: 0,
            last_reason: None,
            health_status: None,
            health_failures: 0,
            last_run: None,
            next_run: None,
            history: Vec::new(),
            stdout_path,
            stderr_path,
        }
    }

    /// Spawns the unit if it is a service and not already running.
    pub async fn start(&mut self) -> Result<(), SupervisorError> {
        if self.status == UnitStatus::Running || self.status == UnitStatus::Building {
            return Ok(());
        }

        if let Some(ref err) = self.unit.broken {
            self.status = UnitStatus::Broken;
            return Err(SupervisorError::General(err.clone()));
        }

        if self.unit.program.is_empty() {
            self.status = UnitStatus::Broken;
            return Err(SupervisorError::General(
                "unit has empty program".to_string(),
            ));
        }

        // 1. Build if ready file does not exist
        if !self.unit.build.is_empty() {
            let needs_build = match &self.unit.ready {
                Some(ready_path) => !Path::new(ready_path).exists(),
                None => false,
            };

            if needs_build {
                self.status = UnitStatus::Building;
                info!(slug = %self.unit.slug, "running build commands for unit");
                if let Some(parent) = self.unit.ready.as_ref().and_then(|r| Path::new(r).parent()) {
                    let _ = std::fs::create_dir_all(parent);
                }

                for b in &self.unit.build {
                    let mut cmd = if cfg!(target_os = "windows") {
                        let mut c = Command::new("cmd.exe");
                        c.args(["/C", b]);
                        c
                    } else {
                        let mut c = Command::new("sh");
                        c.args(["-c", b]);
                        c
                    };
                    cmd.current_dir(&self.unit.cwd);

                    let status = cmd.status().await?;
                    if !status.success() {
                        self.status = UnitStatus::Failed;
                        let msg = format!("build command failed: {b}");
                        self.last_reason = Some(msg.clone());
                        return Err(SupervisorError::General(msg));
                    }
                }
            }
        }

        // 2. Prepare log directory
        if let Some(p) = self.stdout_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }

        // 3. Spawn child process
        let prog = PathBuf::from(&self.unit.program[0]);
        let args: Vec<String> = self.unit.program.iter().skip(1).cloned().collect();

        let spec = ProcessSpec {
            name: self.unit.slug.clone(),
            program: prog,
            args,
            env: self.unit.env.clone(),
            cwd: self.unit.cwd.clone(),
            stdout_path: Some(self.stdout_path.clone()),
            stderr_path: Some(self.stderr_path.clone()),
        };

        match ChildProcess::spawn(&spec) {
            Ok(child) => {
                let pid = child.pid;
                self.child = Some(child);
                self.pid = pid;
                self.status = UnitStatus::Running;
                self.start_time = Some(Instant::now());
                self.last_reason = None;
                self.health_status = Some("probing".to_string());
                self.health_failures = 0;
                info!(slug = %self.unit.slug, pid = ?pid, "started supervised unit");
                Ok(())
            }
            Err(e) => {
                self.status = UnitStatus::Failed;
                self.last_reason = Some(e.to_string());
                error!(slug = %self.unit.slug, error = %e, "failed to spawn unit");
                Err(e)
            }
        }
    }

    /// Stops the child process gracefully.
    pub async fn stop(&mut self) -> Result<(), SupervisorError> {
        if let Some(mut child) = self.child.take() {
            info!(slug = %self.unit.slug, "stopping supervised unit");
            let _ = child.stop(self.unit.stop_timeout).await?;
        }
        self.status = UnitStatus::Stopped;
        self.pid = None;
        self.start_time = None;
        self.health_status = None;
        Ok(())
    }

    /// Executes a oneshot run to completion and records history.
    pub async fn run_oneshot(&mut self) -> Result<RunResult, SupervisorError> {
        if self.unit.program.is_empty() {
            return Err(SupervisorError::General(
                "unit has empty program".to_string(),
            ));
        }

        if let Some(p) = self.stdout_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }

        let start_instant = Instant::now();
        let prog = &self.unit.program[0];
        let args = &self.unit.program[1..];

        let mut cmd = Command::new(prog);
        cmd.args(args);
        cmd.current_dir(&self.unit.cwd);
        cmd.envs(&self.unit.env);

        let out_file = crate::log::open_append(&self.stdout_path)?;
        let err_file = crate::log::open_append(&self.stderr_path)?;
        cmd.stdout(out_file);
        cmd.stderr(err_file);

        let output_status = cmd.status().await;
        let elapsed = start_instant.elapsed();

        let (code, sebab) = match output_status {
            Ok(s) => (s.code().unwrap_or(0), None),
            Err(e) => (-1, Some(e.to_string())),
        };

        let result = RunResult {
            selesai_unix: Utc::now().timestamp(),
            durasi_detik: elapsed.as_secs() as i64,
            kode: code,
            signal: None,
            sebab,
        };

        self.last_run = Some(result.clone());
        self.history.push(result.clone());
        if self.history.len() > 100 {
            self.history.remove(0);
        }

        Ok(result)
    }

    /// Checks the child process exit status.
    pub fn poll_exit(&mut self) -> Option<std::process::ExitStatus> {
        let child = self.child.as_mut()?;

        match child.child.try_wait() {
            Ok(Some(status)) => {
                debug!(slug = %self.unit.slug, status = ?status, "unit process exited");
                self.child = None;
                self.pid = None;
                self.start_time = None;
                self.health_status = None;

                if status.success() {
                    self.status = UnitStatus::Stopped;
                } else {
                    self.status = UnitStatus::Failed;
                    self.last_reason = Some(format!("process exited with status {status}"));
                }
                Some(status)
            }
            Ok(None) => None,
            Err(e) => {
                warn!(slug = %self.unit.slug, error = %e, "error checking process status");
                None
            }
        }
    }

    /// Probes the unit's health check if running and grace period has elapsed.
    pub async fn probe_health(&mut self) {
        if self.status != UnitStatus::Running {
            return;
        }

        let Some(ref health_cfg) = self.unit.health else {
            return;
        };

        let in_grace = self.start_time.map(|s| s.elapsed() < health_cfg.grace).unwrap_or(false);
        if in_grace {
            self.health_status = Some("probing".to_string());
            return;
        }

        match health_cfg.check.check().await {
            Ok(()) => {
                self.health_status = Some("healthy".to_string());
                self.health_failures = 0;
            }
            Err(e) => {
                self.health_failures += 1;
                debug!(slug = %self.unit.slug, failures = self.health_failures, error = %e, "health check probe failed");
                if self.health_failures >= health_cfg.failures_threshold {
                    self.health_status = Some("unhealthy".to_string());
                }
            }
        }
    }

    /// Generates summary representation matching drunnerd API output.
    pub fn summary(&self) -> UnitSummary {
        let uptime_detik = if self.status == UnitStatus::Running || self.status == UnitStatus::Building {
            self.start_time.map(|t| t.elapsed().as_secs() as i64)
        } else {
            None
        };

        let sidik = self.unit.fingerprint();
        let tipe = match self.unit.kind {
            UnitKind::Service => "service".to_string(),
            UnitKind::Oneshot => "oneshot".to_string(),
        };

        let jadwal = self.unit.schedule.as_ref().map(|s| s.to_stable_string());
        let berikutnya_unix = self.next_run.map(|t| t.timestamp());

        UnitSummary {
            slug: self.unit.slug.clone(),
            asal: self.unit.origin.as_str().to_string(),
            status: self.status.as_str().to_string(),
            pid: self.pid,
            uptime_detik,
            restart: self.restart_count,
            sebab: self.last_reason.clone(),
            sehat: self.health_status.clone(),
            dikelola: true,
            sehat_gagal: if self.health_failures > 0 { Some(self.health_failures) } else { None },
            rusak: self.unit.broken.clone(),
            program: self.unit.program.clone(),
            cwd: self.unit.cwd.to_string_lossy().into_owned(),
            env: self.unit.env.clone(),
            sidik,
            tipe,
            manifest: self.unit.manifest_path.to_string_lossy().into_owned(),
            jadwal,
            berikutnya_unix,
            run_terakhir: self.last_run.clone(),
        }
    }
}
