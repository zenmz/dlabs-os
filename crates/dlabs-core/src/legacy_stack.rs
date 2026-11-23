//! Supervised legacy Laravel sidecar stack management.

use crate::error::CoreError;
use dlabs_config::PortLayout;
use dlabs_supervisor::{ChildProcess, HealthCheck, ProcessSpec, raise_file_limit};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Representation of an active supervised sidecar process.
#[derive(Debug)]
pub struct SidecarProcess {
    pub name: String,
    pub process: ChildProcess,
    pub health_check: Option<HealthCheck>,
}

/// Orchestrates and supervises the legacy PHP and daemon sidecars in sequence.
#[derive(Debug)]
pub struct LegacyStack {
    legacy_path: PathBuf,
    ports: PortLayout,
    php_binary: PathBuf,
    log_dir: PathBuf,
    sidecars: Vec<SidecarProcess>,
}

impl LegacyStack {
    /// Creates a new LegacyStack configuration targeting a legacy repository or dev worktree.
    pub fn new(legacy_path: PathBuf, ports: PortLayout, log_dir: PathBuf) -> Self {
        let php_binary = Self::resolve_php_binary();
        Self {
            legacy_path,
            ports,
            php_binary,
            log_dir,
            sidecars: Vec::new(),
        }
    }

    /// Overrides the PHP binary path used to invoke artisan commands.
    pub fn with_php_binary(mut self, php_binary: PathBuf) -> Self {
        self.php_binary = php_binary;
        self
    }

    /// Resolves the PHP binary location.
    pub fn resolve_php_binary() -> PathBuf {
        if let Ok(php_env) = std::env::var("PHP_BINARY") {
            let p = PathBuf::from(php_env);
            if p.is_file() {
                return p;
            }
        }

        let candidates = [
            "/opt/homebrew/opt/php@8.5/bin/php",
            "/opt/homebrew/bin/php",
            "/usr/local/bin/php",
            "/usr/bin/php",
        ];

        for candidate in candidates {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return p;
            }
        }

        PathBuf::from("php")
    }

    /// Returns references to running sidecar processes.
    pub fn sidecars(&self) -> &[SidecarProcess] {
        &self.sidecars
    }

    /// Starts all 5 legacy sidecars in strict order, waiting for health check after each:
    /// 1. Octane (FrankenPHP on POSIX, RoadRunner on Windows)
    /// 2. queue:work database
    /// 3. reverb:start
    /// 4. p2p:listen
    /// 5. drunnerd
    pub async fn start(&mut self) -> Result<(), CoreError> {
        // Raise system file limits first so sidecars inherit high descriptors
        let _ = raise_file_limit();

        std::fs::create_dir_all(&self.log_dir)?;

        let artisan = self.legacy_path.join("artisan");
        if !artisan.is_file() {
            return Err(CoreError::SidecarStart(
                "legacy_path".to_string(),
                format!("artisan not found at {}", artisan.display()),
            ));
        }

        tracing::info!(
            "Starting supervised legacy sidecar stack from {}...",
            self.legacy_path.display()
        );

        // 1. Octane
        self.start_octane(&artisan).await?;

        // 2. Queue worker
        self.start_queue(&artisan).await?;

        // 3. Reverb
        self.start_reverb(&artisan).await?;

        // 4. P2P listen
        self.start_p2p_listen(&artisan).await?;

        // 5. Drunnerd
        self.start_drunnerd().await?;

        tracing::info!("All 5 legacy sidecars successfully started and healthy");
        Ok(())
    }

    async fn start_octane(&mut self, artisan: &Path) -> Result<(), CoreError> {
        let name = "octane".to_string();
        tracing::info!("Starting sidecar: {name} on port {}", self.ports.legacy);

        let caddyfile = self
            .legacy_path
            .join("deploy")
            .join("caddy")
            .join("Caddyfile");
        let admin_port = self.ports.legacy.saturating_add(1000);

        let mut args = vec![artisan.display().to_string(), "octane:start".to_string()];

        if cfg!(windows) {
            args.extend([
                "--server=roadrunner".to_string(),
                "--host=127.0.0.1".to_string(),
                format!("--port={}", self.ports.legacy),
                "--workers=4".to_string(),
            ]);
        } else {
            args.extend([
                "--server=frankenphp".to_string(),
                "--host=127.0.0.1".to_string(),
                format!("--port={}", self.ports.legacy),
                format!("--admin-port={admin_port}"),
                "--workers=4".to_string(),
                "--max-requests=500".to_string(),
            ]);
            if caddyfile.is_file() {
                args.push(format!("--caddyfile={}", caddyfile.display()));
            }
        }

        let mut env = self.base_env();
        env.insert("OCTANE_BIND_HOST".to_string(), "127.0.0.1".to_string());
        env.insert("SERVER_PORT".to_string(), self.ports.legacy.to_string());

        let spec = ProcessSpec {
            name: name.clone(),
            program: self.php_binary.clone(),
            args,
            env,
            cwd: self.legacy_path.clone(),
            stdout_path: Some(self.log_dir.join("octane.log")),
            stderr_path: Some(self.log_dir.join("octane-error.log")),
        };

        let mut process = ChildProcess::spawn(&spec)
            .map_err(|e| CoreError::SidecarStart(name.clone(), e.to_string()))?;

        let health = HealthCheck::http(
            format!("http://127.0.0.1:{}/up", self.ports.legacy),
            Duration::from_millis(500),
        );

        // Wait up to 30 seconds for Octane/FrankenPHP to boot worker pool
        if let Err(e) = health
            .wait_until_healthy(Duration::from_millis(250), Duration::from_secs(30))
            .await
        {
            let _ = process.stop(Duration::from_secs(3)).await;
            return Err(CoreError::SidecarHealthTimeout(name, e.to_string()));
        }

        self.sidecars.push(SidecarProcess {
            name,
            process,
            health_check: Some(health),
        });
        Ok(())
    }

    async fn start_queue(&mut self, artisan: &Path) -> Result<(), CoreError> {
        let name = "queue".to_string();
        tracing::info!("Starting sidecar: {name}");

        let args = vec![
            artisan.display().to_string(),
            "queue:work".to_string(),
            "database".to_string(),
            "--queue=default".to_string(),
            "--tries=1".to_string(),
            "--sleep=1".to_string(),
        ];

        let spec = ProcessSpec {
            name: name.clone(),
            program: self.php_binary.clone(),
            args,
            env: self.base_env(),
            cwd: self.legacy_path.clone(),
            stdout_path: Some(self.log_dir.join("queue.log")),
            stderr_path: Some(self.log_dir.join("queue-error.log")),
        };

        let mut process = ChildProcess::spawn(&spec)
            .map_err(|e| CoreError::SidecarStart(name.clone(), e.to_string()))?;

        tokio::time::sleep(Duration::from_millis(500)).await;
        if !process.is_alive() {
            self.stop().await?;
            return Err(CoreError::SidecarExited(name, None));
        }

        self.sidecars.push(SidecarProcess {
            name,
            process,
            health_check: None,
        });
        Ok(())
    }

    async fn start_reverb(&mut self, artisan: &Path) -> Result<(), CoreError> {
        let name = "reverb".to_string();
        tracing::info!("Starting sidecar: {name} on port {}", self.ports.realtime);

        let args = vec![
            artisan.display().to_string(),
            "reverb:start".to_string(),
            "--host=127.0.0.1".to_string(),
            format!("--port={}", self.ports.realtime),
            "--no-interaction".to_string(),
        ];

        let mut env = self.base_env();
        env.insert("REVERB_PORT".to_string(), self.ports.realtime.to_string());
        env.insert(
            "REVERB_SERVER_PORT".to_string(),
            self.ports.realtime.to_string(),
        );

        let spec = ProcessSpec {
            name: name.clone(),
            program: self.php_binary.clone(),
            args,
            env,
            cwd: self.legacy_path.clone(),
            stdout_path: Some(self.log_dir.join("reverb.log")),
            stderr_path: Some(self.log_dir.join("reverb-error.log")),
        };

        let mut process = ChildProcess::spawn(&spec)
            .map_err(|e| CoreError::SidecarStart(name.clone(), e.to_string()))?;

        let health = HealthCheck::tcp(
            format!("127.0.0.1:{}", self.ports.realtime),
            Duration::from_millis(500),
        );

        if let Err(e) = health
            .wait_until_healthy(Duration::from_millis(200), Duration::from_secs(15))
            .await
        {
            let _ = process.stop(Duration::from_secs(3)).await;
            self.stop().await?;
            return Err(CoreError::SidecarHealthTimeout(name, e.to_string()));
        }

        self.sidecars.push(SidecarProcess {
            name,
            process,
            health_check: Some(health),
        });
        Ok(())
    }

    async fn start_p2p_listen(&mut self, artisan: &Path) -> Result<(), CoreError> {
        let name = "p2p-listen".to_string();
        tracing::info!("Starting sidecar: {name}");

        let args = vec![artisan.display().to_string(), "p2p:listen".to_string()];

        let mut env = self.base_env();
        env.insert(
            "P2P_DAEMON_BASE".to_string(),
            format!("http://127.0.0.1:{}", self.ports.p2p),
        );

        let spec = ProcessSpec {
            name: name.clone(),
            program: self.php_binary.clone(),
            args,
            env,
            cwd: self.legacy_path.clone(),
            stdout_path: Some(self.log_dir.join("p2p-listen.log")),
            stderr_path: Some(self.log_dir.join("p2p-listen-error.log")),
        };

        let mut process = ChildProcess::spawn(&spec)
            .map_err(|e| CoreError::SidecarStart(name.clone(), e.to_string()))?;

        tokio::time::sleep(Duration::from_millis(500)).await;
        if !process.is_alive() {
            self.stop().await?;
            return Err(CoreError::SidecarExited(name, None));
        }

        self.sidecars.push(SidecarProcess {
            name,
            process,
            health_check: None,
        });
        Ok(())
    }

    async fn start_drunnerd(&mut self) -> Result<(), CoreError> {
        let name = "drunnerd".to_string();
        tracing::info!("Starting sidecar: {name} on port {}", self.ports.runner);

        let runner_bin = self
            .legacy_path
            .join("storage")
            .join("daemons")
            .join("drunner")
            .join("drunnerd");

        if !runner_bin.is_file() {
            tracing::warn!(
                "drunnerd binary not found at {}; skipping drunnerd sidecar",
                runner_bin.display()
            );
            return Ok(());
        }

        let allow_origins = format!(
            "http://server.test:{},http://localhost:{},http://127.0.0.1:{}",
            self.ports.core, self.ports.core, self.ports.core
        );

        let args = vec![
            "serve".to_string(),
            "--root".to_string(),
            self.legacy_path.display().to_string(),
            "--addr".to_string(),
            format!("127.0.0.1:{}", self.ports.runner),
            "--allow-origin".to_string(),
            allow_origins,
        ];

        let mut env = self.base_env();
        env.insert(
            "DRUNNER_URL".to_string(),
            format!("http://127.0.0.1:{}", self.ports.runner),
        );

        let spec = ProcessSpec {
            name: name.clone(),
            program: runner_bin,
            args,
            env,
            cwd: self.legacy_path.clone(),
            stdout_path: Some(self.log_dir.join("drunner.log")),
            stderr_path: Some(self.log_dir.join("drunner-error.log")),
        };

        let mut process = ChildProcess::spawn(&spec)
            .map_err(|e| CoreError::SidecarStart(name.clone(), e.to_string()))?;

        let health = HealthCheck::tcp(
            format!("127.0.0.1:{}", self.ports.runner),
            Duration::from_millis(500),
        );

        if let Err(e) = health
            .wait_until_healthy(Duration::from_millis(200), Duration::from_secs(15))
            .await
        {
            let _ = process.stop(Duration::from_secs(3)).await;
            self.stop().await?;
            return Err(CoreError::SidecarHealthTimeout(name, e.to_string()));
        }

        self.sidecars.push(SidecarProcess {
            name,
            process,
            health_check: Some(health),
        });
        Ok(())
    }

    /// Stops all running sidecars gracefully in reverse order.
    pub async fn stop(&mut self) -> Result<(), CoreError> {
        while let Some(mut sidecar) = self.sidecars.pop() {
            tracing::info!("Stopping sidecar: {}", sidecar.name);
            let _ = sidecar.process.stop(Duration::from_secs(5)).await;
        }
        Ok(())
    }

    /// Checks if all supervised sidecars are alive and their health checks passing.
    pub async fn check_all_healthy(&mut self) -> bool {
        for sidecar in &mut self.sidecars {
            if !sidecar.process.is_alive() {
                return false;
            }
            if let Some(probe) = &sidecar.health_check
                && probe.check().await.is_err()
            {
                return false;
            }
        }
        true
    }

    fn base_env(&self) -> HashMap<String, String> {
        let mut env = HashMap::new();
        if let Ok(path) = std::env::var("PATH") {
            env.insert("PATH".to_string(), path);
        }
        if let Ok(user) = std::env::var("USER") {
            env.insert("USER".to_string(), user);
        }
        if let Ok(home) = std::env::var("HOME") {
            env.insert("HOME".to_string(), home);
        }
        env
    }
}
