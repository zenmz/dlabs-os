//! Host sampling, in-memory ring buffer, SSE fan-out and subscriber-driven cadence.

use crate::config::MetricsConfig;
use crate::net::NetSampler;
use crate::procs::{ProcSampler, TOP_LIMIT};
use crate::recorder::Recorder;
use crate::types::{round2, HostInfo, ProcTop, Sample, Usage};
use chrono::Utc;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::sync::{broadcast, mpsc, watch, Notify};
use tracing::debug;

/// Tokio intervals panic on a zero period.
const MIN_PERIOD: Duration = Duration::from_millis(1);

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

/// One sample pre-encoded once per subscriber kind; a kind without subscribers is not encoded.
#[derive(Debug)]
pub struct Frame {
    lean: Option<String>,
    detail: Option<String>,
}

impl Frame {
    pub fn payload(&self, detail: bool) -> Option<&str> {
        if detail {
            self.detail.as_deref()
        } else {
            self.lean.as_deref()
        }
    }
}

/// Keeps an SSE subscriber counted until its stream drops.
#[derive(Debug)]
pub struct SubscriberGuard {
    collector: Arc<Collector>,
    detail: bool,
}

impl Drop for SubscriberGuard {
    fn drop(&mut self) {
        self.collector.subs.fetch_sub(1, Ordering::SeqCst);
        if self.detail {
            self.collector.detail_subs.fetch_sub(1, Ordering::SeqCst);
        }
        debug!(detail = self.detail, "SSE subscriber disconnected");
    }
}

/// Samples the host, keeps an in-memory ring buffer and fans samples out to SSE subscribers.
#[derive(Debug)]
pub struct Collector {
    mountpoint: PathBuf,
    history_size: usize,
    host: HostInfo,
    interfaces: RwLock<Vec<String>>,
    ring: RwLock<VecDeque<Sample>>,
    top: RwLock<Option<Arc<ProcTop>>>,
    subs: AtomicUsize,
    detail_subs: AtomicUsize,
    wake_tx: mpsc::Sender<()>,
    proc_wake: Notify,
    broadcast_tx: broadcast::Sender<Arc<Frame>>,
}

impl Collector {
    /// Creates a collector; the receiver feeds `run_loop` with 0 -> 1 subscriber edges.
    pub fn new(cfg: &MetricsConfig) -> (Arc<Self>, mpsc::Receiver<()>) {
        let history_size = cfg.history_size.max(1);
        let (wake_tx, wake_rx) = mpsc::channel(1);
        let (broadcast_tx, _) = broadcast::channel(8);

        let sys =
            System::new_with_specifics(RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing()));
        let model = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Unknown CPU".to_string());

        let collector = Arc::new(Self {
            mountpoint: cfg.mountpoint.clone(),
            history_size,
            host: HostInfo {
                model,
                cores: sys.cpus().len(),
                mount: cfg.mountpoint.to_string_lossy().into_owned(),
                interval_ms: u64::try_from(cfg.interval.as_millis()).unwrap_or(u64::MAX),
                interfaces: Vec::new(),
                processes: true,
            },
            interfaces: RwLock::new(Vec::new()),
            ring: RwLock::new(VecDeque::with_capacity(history_size)),
            top: RwLock::new(None),
            subs: AtomicUsize::new(0),
            detail_subs: AtomicUsize::new(0),
            wake_tx,
            proc_wake: Notify::new(),
            broadcast_tx,
        });

        (collector, wake_rx)
    }

    /// Host metadata with the current physical interfaces.
    pub fn host_info(&self) -> HostInfo {
        HostInfo {
            interfaces: read(&self.interfaces).clone(),
            ..self.host.clone()
        }
    }

    fn top(&self) -> Option<Arc<ProcTop>> {
        read(&self.top).clone()
    }

    /// Newest sample including the current top-process table.
    pub fn latest(&self) -> Option<Sample> {
        let mut s = read(&self.ring).back()?.clone();
        s.procs = self.top();
        Some(s)
    }

    /// Copy of the in-memory ring buffer, oldest first.
    pub fn history(&self) -> Vec<Sample> {
        read(&self.ring).iter().cloned().collect()
    }

    /// Registers an SSE subscriber; `detail` also enables process sampling.
    pub fn subscribe(self: &Arc<Self>, detail: bool) -> (broadcast::Receiver<Arc<Frame>>, SubscriberGuard) {
        let rx = self.broadcast_tx.subscribe();
        if self.subs.fetch_add(1, Ordering::SeqCst) == 0 {
            let _ = self.wake_tx.try_send(());
        }
        if detail && self.detail_subs.fetch_add(1, Ordering::SeqCst) == 0 {
            self.proc_wake.notify_one();
        }
        let guard = SubscriberGuard {
            collector: Arc::clone(self),
            detail,
        };
        (rx, guard)
    }

    pub fn subscriber_count(&self) -> usize {
        self.subs.load(Ordering::SeqCst)
    }

    pub fn detail_subscriber_count(&self) -> usize {
        self.detail_subs.load(Ordering::SeqCst)
    }

    /// Renders the payload a subscriber kind receives; lean drops per-core, interfaces and processes.
    pub fn encode(&self, s: &Sample, detail: bool) -> String {
        let json = if detail {
            let mut full = s.clone();
            full.procs = self.top();
            serde_json::to_string(&full)
        } else {
            serde_json::to_string(&s.lean())
        };
        json.unwrap_or_default()
    }

    /// Encodes `s` once per subscriber kind that is currently connected.
    fn frame(&self, s: &mut Sample) -> Option<Frame> {
        let all = self.subscriber_count();
        if all == 0 {
            return None;
        }
        let detail_n = self.detail_subscriber_count();
        let lean = (all > detail_n)
            .then(|| serde_json::to_string(&s.lean()).unwrap_or_default());
        let detail = (detail_n > 0).then(|| {
            s.procs = self.top();
            let json = serde_json::to_string(&*s).unwrap_or_default();
            s.procs = None;
            json
        });
        Some(Frame { lean, detail })
    }

    fn publish(&self, mut s: Sample) -> Sample {
        let frame = self.frame(&mut s);
        let lean = s.lean();
        {
            let mut ring = write(&self.ring);
            if ring.len() >= self.history_size {
                ring.pop_front();
            }
            ring.push_back(s);
        }
        if let Some(frame) = frame {
            let _ = self.broadcast_tx.send(Arc::new(frame));
        }
        lean
    }

    fn set_interfaces(&self, list: Option<Vec<String>>) {
        if let Some(list) = list {
            *write(&self.interfaces) = list;
        }
    }

    /// Samples until shutdown: `interval` while SSE subscribers exist, `idle_interval` otherwise.
    /// Upshift is eager via the wake channel; downshift is lazy on the next tick.
    pub async fn run_loop(
        self: Arc<Self>,
        mut wake_rx: mpsc::Receiver<()>,
        mut recorder: Option<Recorder>,
        interval: Duration,
        idle_interval: Duration,
        mut shutdown: watch::Receiver<bool>,
    ) {
        let interval = interval.max(MIN_PERIOD);
        let idle_interval = idle_interval.max(MIN_PERIOD);
        let mut sampler = HostSampler::new(self.mountpoint.clone());
        self.set_interfaces(sampler.prime(Instant::now()));

        let mut cur = if self.subscriber_count() > 0 {
            interval
        } else {
            idle_interval
        };
        let mut ticker = tokio::time::interval(cur);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            tokio::select! {
                _ = shutdown.changed() => break,
                Some(()) = wake_rx.recv() => {
                    if self.subscriber_count() == 0 || cur == interval {
                        continue;
                    }
                    // re-prime so the first fast sample is a ~interval delta, not an idle-gap average
                    self.set_interfaces(sampler.prime(Instant::now()));
                    cur = interval;
                    ticker = delayed_interval(cur);
                    debug!(cadence = ?cur, "metrics collector upshifted");
                }
                _ = ticker.tick() => {
                    let (sample, ifaces) = sampler.sample(Instant::now());
                    self.set_interfaces(ifaces);
                    let lean = self.publish(sample);
                    if let Some(rec) = recorder.as_mut() {
                        rec.add(&lean).await;
                    }
                    let want = if self.subscriber_count() > 0 { interval } else { idle_interval };
                    if want != cur {
                        cur = want;
                        ticker = delayed_interval(cur);
                    }
                }
            }
        }

        if let Some(rec) = recorder.as_mut() {
            rec.flush().await;
        }
    }

    /// Refreshes the top-process table only while a detail subscriber is connected.
    pub async fn run_procs(self: Arc<Self>, every: Duration, mut shutdown: watch::Receiver<bool>) {
        let every = every.max(MIN_PERIOD);
        let sampler = Arc::new(Mutex::new(ProcSampler::new(TOP_LIMIT, every / 2)));
        let mut ticker = delayed_interval(every);

        loop {
            if self.detail_subscriber_count() == 0 {
                sampler.lock().unwrap_or_else(PoisonError::into_inner).reset();
                *write(&self.top) = None;
                tokio::select! {
                    _ = shutdown.changed() => return,
                    () = self.proc_wake.notified() => {
                        self.refresh_procs(&sampler).await;
                        // restart so the next delta spans a full interval
                        ticker = delayed_interval(every);
                        continue;
                    }
                }
            }
            tokio::select! {
                _ = shutdown.changed() => return,
                () = self.proc_wake.notified() => {}
                _ = ticker.tick() => self.refresh_procs(&sampler).await,
            }
        }
    }

    async fn refresh_procs(&self, sampler: &Arc<Mutex<ProcSampler>>) {
        let sampler = Arc::clone(sampler);
        let refreshed = tokio::task::spawn_blocking(move || {
            sampler
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .refresh(Instant::now(), Utc::now().timestamp())
        })
        .await;
        if let Ok(top) = refreshed {
            *write(&self.top) = Some(Arc::new(top));
        }
    }
}

/// Like Go's `time.NewTicker`: the first tick comes one period from now.
fn delayed_interval(period: Duration) -> tokio::time::Interval {
    let mut t = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    t
}

fn pct(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        round2(part as f64 / whole as f64 * 100.0)
    }
}

fn clamp_pct(v: f32) -> f64 {
    round2(f64::from(v).clamp(0.0, 100.0))
}

/// CPU, memory, disk and network readers; CPU and network report deltas since the previous call.
#[derive(Debug)]
struct HostSampler {
    sys: System,
    disks: Disks,
    net: NetSampler,
    mountpoint: PathBuf,
}

impl HostSampler {
    fn new(mountpoint: PathBuf) -> Self {
        Self {
            sys: System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                    .with_memory(MemoryRefreshKind::everything()),
            ),
            disks: Disks::new_with_refreshed_list(),
            net: NetSampler::new(),
            mountpoint,
        }
    }

    /// Resets the CPU and network delta baselines; returns the interface list when it was refreshed.
    fn prime(&mut self, now: Instant) -> Option<Vec<String>> {
        self.sys.refresh_cpu_usage();
        self.net.prime(now)
    }

    fn sample(&mut self, now: Instant) -> (Sample, Option<Vec<String>>) {
        self.sys.refresh_cpu_usage();
        self.sys
            .refresh_memory_specifics(MemoryRefreshKind::everything());
        self.disks.refresh(true);
        let (net, ifaces) = self.net.sample(now);

        let ram_used = self.sys.used_memory();
        let ram_total = self.sys.total_memory();
        let swap_used = self.sys.used_swap();
        let swap_total = self.sys.total_swap();

        let sample = Sample {
            ts: Utc::now().timestamp(),
            cpu_pct: clamp_pct(self.sys.global_cpu_usage()),
            per_cpu_pct: self.sys.cpus().iter().map(|c| clamp_pct(c.cpu_usage())).collect(),
            ram: Usage {
                used: ram_used,
                total: ram_total,
                pct: pct(ram_used, ram_total),
            },
            swap: Usage {
                used: swap_used,
                total: swap_total,
                pct: pct(swap_used, swap_total),
            },
            disk: disk_usage(&self.disks, &self.mountpoint),
            net,
            ..Default::default()
        };
        (sample, ifaces)
    }
}

/// Usage of the filesystem holding `mountpoint` (longest matching mount point).
fn disk_usage(disks: &Disks, mountpoint: &Path) -> Usage {
    let disk = disks
        .iter()
        .filter(|d| mountpoint.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .or_else(|| disks.first());
    let Some(d) = disk else {
        return Usage::default();
    };
    let total = d.total_space();
    let used = total.saturating_sub(d.available_space());
    Usage {
        used,
        total,
        pct: pct(used, total),
    }
}
