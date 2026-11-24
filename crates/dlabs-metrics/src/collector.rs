//! Metric sampling collector using sysinfo, ring buffer, and dynamic subscriber cadence.

use crate::store::MetricsStore;
use crate::types::{round2, HostInfo, Sample, Usage};
use chrono::Utc;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::sync::{broadcast, mpsc, RwLock};
use tracing::{debug, error, info};

/// Guard that automatically decrements active subscribers count when an SSE stream drops.
#[derive(Debug)]
pub struct SubscriberGuard {
    active_subs: Arc<AtomicUsize>,
    wake_tx: mpsc::Sender<()>,
}

impl Drop for SubscriberGuard {
    fn drop(&mut self) {
        let prev = self.active_subs.fetch_sub(1, Ordering::SeqCst);
        let remaining = prev.saturating_sub(1);
        let _ = self.wake_tx.try_send(());
        debug!(remaining, "SSE subscriber disconnected");
    }
}

/// Collector holding in-memory state and sampling CPU/RAM/Disk via sysinfo.
#[derive(Debug)]
pub struct Collector {
    mountpoint: PathBuf,
    history_size: usize,
    ring: RwLock<VecDeque<Sample>>,
    latest: RwLock<Option<Sample>>,
    host_info: HostInfo,
    active_subs: Arc<AtomicUsize>,
    wake_tx: mpsc::Sender<()>,
    broadcast_tx: broadcast::Sender<Sample>,
}

impl Collector {
    /// Creates a new Collector with the specified mountpoint and history capacity.
    pub fn new(mountpoint: PathBuf, history_size: usize) -> (Arc<Self>, mpsc::Receiver<()>) {
        let hist_size = history_size.max(1);
        let (wake_tx, wake_rx) = mpsc::channel(8);
        let (broadcast_tx, _) = broadcast::channel(64);

        // Detect initial host information
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::everything()),
        );
        sys.refresh_cpu_all();
        let model = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".to_string());
        let cores = sys.cpus().len();
        let host_info = HostInfo { model, cores };

        let collector = Arc::new(Self {
            mountpoint,
            history_size: hist_size,
            ring: RwLock::new(VecDeque::with_capacity(hist_size)),
            latest: RwLock::new(None),
            host_info,
            active_subs: Arc::new(AtomicUsize::new(0)),
            wake_tx,
            broadcast_tx,
        });

        (collector, wake_rx)
    }

    /// Returns static host metadata.
    pub fn host_info(&self) -> &HostInfo {
        &self.host_info
    }

    /// Returns the most recently sampled metrics snapshot.
    pub async fn latest(&self) -> Option<Sample> {
        self.latest.read().await.clone()
    }

    /// Returns a copy of the in-memory ring buffer (up to history_size).
    pub async fn history(&self) -> Vec<Sample> {
        self.ring.read().await.iter().cloned().collect()
    }

    /// Subscribes to new samples over a broadcast channel. Returns a guard tracking active subscriber count.
    pub fn subscribe(&self) -> (broadcast::Receiver<Sample>, SubscriberGuard) {
        let prev = self.active_subs.fetch_add(1, Ordering::SeqCst);
        let guard = SubscriberGuard {
            active_subs: Arc::clone(&self.active_subs),
            wake_tx: self.wake_tx.clone(),
        };

        // If edge 0 -> 1, wake collector immediately for fast cadence
        if prev == 0 {
            let _ = self.wake_tx.try_send(());
        }

        (self.broadcast_tx.subscribe(), guard)
    }

    /// Returns current active subscriber count.
    pub fn subscriber_count(&self) -> usize {
        self.active_subs.load(Ordering::SeqCst)
    }

    /// Samples the host metrics once using sysinfo.
    fn sample_once(
        sys: &mut System,
        disks: &mut Disks,
        mountpoint: &Path,
    ) -> Sample {
        sys.refresh_cpu_all();
        sys.refresh_memory_specifics(MemoryRefreshKind::everything());
        disks.refresh(false);

        let ts = Utc::now().timestamp();
        let cpu_pct = round2(sys.global_cpu_usage() as f64);
        let per_cpu_pct: Vec<f64> = sys.cpus().iter().map(|c| round2(c.cpu_usage() as f64)).collect();

        // RAM
        let ram_used = sys.used_memory();
        let ram_total = sys.total_memory();
        let ram_pct = if ram_total > 0 {
            round2((ram_used as f64 / ram_total as f64) * 100.0)
        } else {
            0.0
        };

        // Swap
        let swap_used = sys.used_swap();
        let swap_total = sys.total_swap();
        let swap_pct = if swap_total > 0 {
            round2((swap_used as f64 / swap_total as f64) * 100.0)
        } else {
            0.0
        };

        // Disk (match closest mountpoint)
        let disk_usage = {
            let matching_disk = disks
                .iter()
                .filter(|d| mountpoint.starts_with(d.mount_point()))
                .max_by_key(|d| d.mount_point().as_os_str().len())
                .or_else(|| disks.first());

            if let Some(d) = matching_disk {
                let total = d.total_space();
                let avail = d.available_space();
                let used = total.saturating_sub(avail);
                let pct = if total > 0 {
                    round2((used as f64 / total as f64) * 100.0)
                } else {
                    0.0
                };
                Usage {
                    used,
                    total,
                    pct,
                }
            } else {
                Usage::default()
            }
        };

        Sample {
            ts,
            cpu_pct,
            per_cpu_pct: Some(per_cpu_pct),
            ram: Usage {
                used: ram_used,
                total: ram_total,
                pct: ram_pct,
            },
            swap: Usage {
                used: swap_used,
                total: swap_total,
                pct: swap_pct,
            },
            disk: disk_usage,
        }
    }

    /// Background loop running dynamic sampling and persistence.
    pub async fn run_loop(
        self: Arc<Self>,
        mut wake_rx: mpsc::Receiver<()>,
        store: Option<Arc<MetricsStore>>,
        interval: Duration,
        idle_interval: Duration,
        persist_interval: Duration,
        mut shutdown_rx: tokio::sync::oneshot::Receiver<()>,
    ) {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        let mut disks = Disks::new_with_refreshed_list();

        // Prime CPU baseline so first read delta is accurate
        sys.refresh_cpu_all();

        let mut current_cadence = if self.subscriber_count() > 0 {
            interval
        } else {
            idle_interval
        };

        let mut ticker = tokio::time::interval(current_cadence);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        let mut last_persist = tokio::time::Instant::now();

        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    info!("metrics collector loop received shutdown signal");
                    break;
                }
                // Edge trigger: new subscriber connected or disconnected
                Some(()) = wake_rx.recv() => {
                    let subs = self.subscriber_count();
                    let target_cadence = if subs > 0 { interval } else { idle_interval };

                    if target_cadence != current_cadence {
                        if subs > 0 {
                            // Re-prime CPU before fast cadence begins
                            sys.refresh_cpu_all();
                        }
                        current_cadence = target_cadence;
                        ticker = tokio::time::interval(current_cadence);
                        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                        debug!(cadence = ?current_cadence, subs, "metrics collector cadence shifted");
                    }
                }
                _ = ticker.tick() => {
                    let sample = Self::sample_once(&mut sys, &mut disks, &self.mountpoint);

                    // Update in-memory state
                    {
                        let mut latest = self.latest.write().await;
                        *latest = Some(sample.clone());

                        let mut ring = self.ring.write().await;
                        ring.push_back(sample.clone());
                        while ring.len() > self.history_size {
                            ring.pop_front();
                        }
                    }

                    // Broadcast to active SSE subscribers (non-blocking)
                    let _ = self.broadcast_tx.send(sample.clone());

                    // Persist to SQLite ring buffer if cadence reached
                    if let Some(store) = &store.as_ref().filter(|_| last_persist.elapsed() >= persist_interval) {
                        if let Err(e) = store.insert(&sample).await {
                            error!(error = %e, "failed to persist metric sample to sqlite");
                        }
                        last_persist = tokio::time::Instant::now();
                    }

                    // Adjust cadence if subscribers changed
                    let subs = self.subscriber_count();
                    let target = if subs > 0 { interval } else { idle_interval };
                    if target != current_cadence {
                        current_cadence = target;
                        ticker = tokio::time::interval(current_cadence);
                        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                    }
                }
            }
        }
    }
}
