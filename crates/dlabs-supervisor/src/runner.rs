//! Central supervisor manager managing all watchers, dependencies, and reload cycles.

use crate::discovery::{scan_manifests, DiscoveryResult};
use crate::error::SupervisorError;
use crate::unit::{RestartPolicy, RunResult, UnitKind, UnitSummary};
use crate::watcher::{UnitStatus, Watcher};
use dlabs_jobs::scheduler::schedule::due;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{debug, info, warn};

/// Central manager orchestrating all discovered units.
pub struct SupervisorManager {
    root: PathBuf,
    package_roots: Vec<PathBuf>,
    log_dir: PathBuf,
    in_process: HashSet<String>,
    watchers: Arc<RwLock<HashMap<String, Arc<RwLock<Watcher>>>>>,
    missing_deps: Arc<RwLock<Vec<String>>>,
    shutdown_flag: Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for SupervisorManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SupervisorManager")
            .field("root", &self.root)
            .field("package_roots", &self.package_roots)
            .field("log_dir", &self.log_dir)
            .finish()
    }
}

impl SupervisorManager {
    /// Creates a new SupervisorManager; `package_roots` add installed `plugins/` + `widgets/` beside `root`,
    /// and `in_process` slugs are served by the host itself and never spawned.
    pub fn new(root: PathBuf, package_roots: Vec<PathBuf>, log_dir: PathBuf, in_process: HashSet<String>) -> Arc<Self> {
        let mgr = Arc::new(Self {
            root,
            package_roots,
            log_dir,
            in_process,
            watchers: Arc::new(RwLock::new(HashMap::new())),
            missing_deps: Arc::new(RwLock::new(Vec::new())),
            shutdown_flag: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });

        // Spawn background supervision and scheduler loop
        let mgr_clone = Arc::clone(&mgr);
        tokio::spawn(async move {
            mgr_clone.run_supervision_loop().await;
        });

        mgr
    }

    /// Performs discovery and reconciles live watchers against disk manifests.
    pub async fn load(&self) -> Result<(), SupervisorError> {
        let DiscoveryResult { mut units, missing_dependencies } = scan_manifests(&self.root, &self.package_roots);
        units.retain(|unit| !self.in_process.contains(&unit.slug));

        {
            let mut missing_guard = self.missing_deps.write().await;
            *missing_guard = missing_dependencies;
        }

        let mut discovered_map = HashMap::new();
        for u in units {
            discovered_map.insert(u.slug.clone(), u);
        }

        let mut current_watchers = self.watchers.write().await;

        // 1. Remove watchers that vanished
        let to_remove: Vec<String> = current_watchers
            .keys()
            .filter(|slug| !discovered_map.contains_key(*slug))
            .cloned()
            .collect();

        for slug in to_remove {
            if let Some(w_lock) = current_watchers.remove(&slug) {
                let mut w = w_lock.write().await;
                info!(slug = %slug, "stopping removed daemon unit");
                let _ = w.stop().await;
            }
        }

        // 2. Add or update units
        let order = order_units(&discovered_map);
        for slug in order {
            let unit = match discovered_map.remove(&slug) {
                Some(u) => u,
                None => continue,
            };

            if let Some(existing_w) = current_watchers.get(&slug) {
                let mut w = existing_w.write().await;
                let changed = w.unit.fingerprint() != unit.fingerprint() || w.unit.broken != unit.broken;

                if changed {
                    info!(slug = %slug, "restarting modified daemon unit");
                    let _ = w.stop().await;
                    w.unit = unit;
                    if w.unit.enabled && w.unit.kind == UnitKind::Service {
                        let _ = w.start().await;
                    }
                } else {
                    // Outside the fingerprint, so applied to the live process without restarting it.
                    w.unit.memory_max = unit.memory_max;
                    w.unit.memory_interval = unit.memory_interval;
                }
            } else {
                let should_start = unit.enabled && unit.kind == UnitKind::Service;
                let mut w = Watcher::new(unit, &self.log_dir);
                if should_start {
                    let _ = w.start().await;
                }
                current_watchers.insert(slug, Arc::new(RwLock::new(w)));
            }
        }

        Ok(())
    }

    /// Starts a specific unit.
    pub async fn start(&self, slug: &str) -> Result<(), SupervisorError> {
        let w_lock = {
            let map = self.watchers.read().await;
            map.get(slug).cloned()
        };

        if let Some(w_lock) = w_lock {
            let mut w = w_lock.write().await;
            w.start().await
        } else {
            Err(SupervisorError::General(format!("unknown unit: {slug}")))
        }
    }

    /// Stops a specific unit.
    pub async fn stop(&self, slug: &str) -> Result<(), SupervisorError> {
        let w_lock = {
            let map = self.watchers.read().await;
            map.get(slug).cloned()
        };

        if let Some(w_lock) = w_lock {
            let mut w = w_lock.write().await;
            w.stop().await
        } else {
            Err(SupervisorError::General(format!("unknown unit: {slug}")))
        }
    }

    /// Restarts a specific unit.
    pub async fn restart(&self, slug: &str) -> Result<(), SupervisorError> {
        let w_lock = {
            let map = self.watchers.read().await;
            map.get(slug).cloned()
        };

        if let Some(w_lock) = w_lock {
            let mut w = w_lock.write().await;
            let _ = w.stop().await;
            w.start().await
        } else {
            Err(SupervisorError::General(format!("unknown unit: {slug}")))
        }
    }

    /// Executes a oneshot run now.
    pub async fn run_oneshot(&self, slug: &str) -> Result<RunResult, SupervisorError> {
        let w_lock = {
            let map = self.watchers.read().await;
            map.get(slug).cloned()
        };

        if let Some(w_lock) = w_lock {
            let mut w = w_lock.write().await;
            w.run_oneshot().await
        } else {
            Err(SupervisorError::General(format!("unknown unit: {slug}")))
        }
    }

    /// Returns summary of a single unit.
    pub async fn summary(&self, slug: &str) -> Option<UnitSummary> {
        let map = self.watchers.read().await;
        if let Some(w_lock) = map.get(slug) {
            let w = w_lock.read().await;
            Some(w.summary())
        } else {
            None
        }
    }

    /// Returns summaries for all known units.
    pub async fn all(&self) -> Vec<UnitSummary> {
        let map = self.watchers.read().await;
        let mut list = Vec::with_capacity(map.len());
        for w_lock in map.values() {
            let w = w_lock.read().await;
            list.push(w.summary());
        }
        list.sort_by(|a, b| a.slug.cmp(&b.slug));
        list
    }

    /// Returns missing required dependencies.
    pub async fn missing(&self) -> Vec<String> {
        let missing = self.missing_deps.read().await;
        missing.clone()
    }

    /// Returns run history for a scheduled oneshot unit.
    pub async fn history(&self, slug: &str, limit: usize) -> Vec<RunResult> {
        let map = self.watchers.read().await;
        if let Some(w_lock) = map.get(slug) {
            let w = w_lock.read().await;
            let n = limit.min(w.history.len());
            w.history.iter().rev().take(n).cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Reads the last `tail` lines from a unit's log.
    pub async fn logs(&self, slug: &str, tail: usize) -> Vec<String> {
        let log_file = self.log_dir.join(format!("{slug}.log"));
        if !log_file.exists() {
            return Vec::new();
        }

        if let Ok(content) = std::fs::read_to_string(&log_file) {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(tail);
            lines[start..].iter().map(|s| (*s).to_string()).collect()
        } else {
            Vec::new()
        }
    }

    /// Background monitoring and scheduler loop.
    async fn run_supervision_loop(&self) {
        let mut interval = tokio::time::interval(Duration::from_millis(1000));
        let mut last_health_check = std::time::Instant::now();

        while !self.shutdown_flag.load(std::sync::atomic::Ordering::SeqCst) {
            interval.tick().await;

            let watchers = {
                let map = self.watchers.read().await;
                map.values().cloned().collect::<Vec<_>>()
            };

            let should_check_health = last_health_check.elapsed() >= Duration::from_secs(5);
            if should_check_health {
                last_health_check = std::time::Instant::now();
            }

            for w_lock in watchers {
                let mut w = w_lock.write().await;

                // 1. Poll running process status
                if w.status == UnitStatus::Running {
                    if let Some(exit_status) = w.poll_exit() {
                        if !exit_status.success() && w.unit.restart != RestartPolicy::Never {
                            w.restart_count += 1;
                            if w.unit.crashloop.record_failure(std::time::Instant::now()) {
                                w.status = UnitStatus::Crashloop;
                                warn!(slug = %w.unit.slug, "unit entered crashloop");
                            } else {
                                let delay = w.unit.backoff.next_delay();
                                debug!(slug = %w.unit.slug, delay = ?delay, "backing off restart");
                                let _ = w.start().await;
                            }
                        }
                    } else if w.sample_memory() {
                        // Restarted even under `restart: never`: the process was alive, the runner stopped it.
                        let _ = w.stop().await;
                        w.restart_count += 1;
                        if w.unit.crashloop.record_failure(std::time::Instant::now()) {
                            w.status = UnitStatus::Crashloop;
                            warn!(slug = %w.unit.slug, "unit entered crashloop");
                        } else {
                            let _ = w.start().await;
                        }
                    } else if should_check_health {
                        w.probe_health().await;
                        if w.health_status.as_deref() == Some("unhealthy") {
                            let should_restart = w.unit.health.as_ref().map(|h| h.on_failure_restart).unwrap_or(false);
                            if should_restart {
                                warn!(slug = %w.unit.slug, "restarting unhealthy unit");
                                let _ = w.stop().await;
                                let _ = w.start().await;
                            }
                        }
                    }
                }

                // 2. Check oneshot schedule
                if let (UnitKind::Oneshot, Some(sched)) = (w.unit.kind, w.unit.schedule.as_ref()) {
                    let now = chrono::Utc::now();
                    let (is_due, next_target) = due(now, w.next_run, sched);
                    w.next_run = next_target;
                    if is_due {
                        let _ = w.run_oneshot().await;
                    }
                }
            }
        }
    }

    /// Stops all running units and terminates background loops.
    pub async fn shutdown(&self) {
        self.shutdown_flag.store(true, std::sync::atomic::Ordering::SeqCst);
        let watchers = {
            let map = self.watchers.read().await;
            map.values().cloned().collect::<Vec<_>>()
        };

        for w_lock in watchers {
            let mut w = w_lock.write().await;
            let _ = w.stop().await;
        }
    }
}

/// Computes topological dependency ordering for units based on `requires`.
fn order_units(units: &HashMap<String, crate::unit::Unit>) -> Vec<String> {
    let mut in_degree: HashMap<&str, usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();

    for slug in units.keys() {
        in_degree.insert(slug.as_str(), 0);
        adj.insert(slug.as_str(), Vec::new());
    }

    for (slug, u) in units {
        for req in &u.requires {
            if units.contains_key(req) {
                adj.entry(req.as_str()).or_default().push(slug.as_str());
                *in_degree.entry(slug.as_str()).or_default() += 1;
            }
        }
    }

    let mut queue = VecDeque::new();
    for (slug, &deg) in &in_degree {
        if deg == 0 {
            queue.push_back(*slug);
        }
    }

    let mut result = Vec::new();
    while let Some(node) = queue.pop_front() {
        result.push(node.to_string());
        if let Some(neighbors) = adj.get(node) {
            for &next in neighbors {
                if let Some(deg) = in_degree.get_mut(next) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    // Append any cycles or remaining units
    for slug in units.keys() {
        if !result.contains(slug) {
            result.push(slug.clone());
        }
    }

    result
}
