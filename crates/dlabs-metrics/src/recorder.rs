//! Persists live samples as per-window buckets (avg + peak) and tracks threshold events.

use crate::store::MetricsStore;
use crate::types::{round2, Event, Sample};
use std::sync::Arc;
use std::time::Duration;
use tracing::error;

/// Accumulates live samples between DB writes so the persisted row is the window's avg/max, not one instant.
#[derive(Debug, Default)]
pub struct Bucket {
    n: u32,
    cpu: f64,
    ram: f64,
    swap: f64,
    rx: f64,
    tx: f64,
    cpu_max: f64,
    ram_max: f64,
    rx_max: f64,
    tx_max: f64,
    last: Sample,
}

impl Bucket {
    pub fn add(&mut self, s: &Sample) {
        self.n += 1;
        self.cpu += s.cpu_pct;
        self.ram += s.ram.pct;
        self.swap += s.swap.pct;
        self.rx += s.net.rx_bps;
        self.tx += s.net.tx_bps;
        self.cpu_max = self.cpu_max.max(s.cpu_pct);
        self.ram_max = self.ram_max.max(s.ram.pct);
        self.rx_max = self.rx_max.max(s.net.rx_bps);
        self.tx_max = self.tx_max.max(s.net.tx_bps);
        self.last = s.lean();
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// The row written to SQLite: averages for rates/percentages, the latest value for byte gauges.
    pub fn summary(&self) -> Sample {
        let n = f64::from(self.n);
        let mut s = self.last.lean();
        s.cpu_pct = round2(self.cpu / n);
        s.cpu_max = self.cpu_max;
        s.ram.pct = round2(self.ram / n);
        s.ram_max = self.ram_max;
        s.swap.pct = round2(self.swap / n);
        s.net.rx_bps = round2(self.rx / n);
        s.net.tx_bps = round2(self.tx / n);
        s.net.rx_max = self.rx_max;
        s.net.tx_max = self.tx_max;
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metric {
    Cpu,
    Ram,
    Swap,
    Disk,
}

impl Metric {
    pub fn as_str(self) -> &'static str {
        match self {
            Metric::Cpu => "cpu",
            Metric::Ram => "ram",
            Metric::Swap => "swap",
            Metric::Disk => "disk",
        }
    }

    fn value(self, s: &Sample) -> f64 {
        match self {
            Metric::Cpu => s.cpu_pct,
            Metric::Ram => s.ram.pct,
            Metric::Swap => s.swap.pct,
            Metric::Disk => s.disk.pct,
        }
    }
}

/// Raises an event once a metric stays at or above `threshold` for `sustain`, and clears it after it stays
/// below `threshold - hysteresis` for `clear`.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub metric: Metric,
    pub threshold: f64,
    pub hysteresis: f64,
    pub sustain: Duration,
    pub clear: Duration,
}

#[derive(Debug, Default)]
struct RuleState {
    /// Highest value since the metric crossed the threshold, so the event peak includes the sustain window.
    max_since: f64,
    above: bool,
    below: bool,
    above_since: i64,
    below_since: i64,
    open: Option<Event>,
}

fn elapsed(from: i64, to: i64) -> Duration {
    Duration::from_secs(u64::try_from(to - from).unwrap_or(0))
}

/// Tracks rules over sample timestamps, so the same rule works at the live cadence and the idle cadence.
#[derive(Debug)]
pub struct Evaluator {
    rules: Vec<Rule>,
    states: Vec<RuleState>,
}

impl Evaluator {
    pub fn new(rules: Vec<Rule>) -> Self {
        let states = rules.iter().map(|_| RuleState::default()).collect();
        Self { rules, states }
    }

    /// Returns events opened and closed by this sample; ongoing events get their peak updated in place.
    pub fn observe(&mut self, s: &Sample) -> (Vec<Event>, Vec<Event>) {
        let mut opened = Vec::new();
        let mut closed = Vec::new();
        for (r, st) in self.rules.iter().zip(self.states.iter_mut()) {
            let v = r.metric.value(s);
            let Some(open) = st.open.as_mut() else {
                if v < r.threshold {
                    st.above = false;
                    continue;
                }
                if !st.above {
                    st.above = true;
                    st.above_since = s.ts;
                    st.max_since = v;
                }
                st.max_since = st.max_since.max(v);
                if elapsed(st.above_since, s.ts) >= r.sustain {
                    let ev = Event {
                        metric: r.metric.as_str().to_string(),
                        threshold: r.threshold,
                        peak: st.max_since,
                        started_at: st.above_since,
                        ..Default::default()
                    };
                    opened.push(ev.clone());
                    st.open = Some(ev);
                    st.below = false;
                }
                continue;
            };
            open.peak = open.peak.max(v);
            if v >= r.threshold - r.hysteresis {
                st.below = false;
                continue;
            }
            if !st.below {
                st.below = true;
                st.below_since = s.ts;
            }
            if elapsed(st.below_since, s.ts) >= r.clear {
                if let Some(mut ev) = st.open.take() {
                    ev.ended_at = Some(st.below_since);
                    closed.push(ev);
                }
                st.above = false;
                st.below = false;
            }
        }
        (opened, closed)
    }

    /// Records the database id of the ongoing event for `metric`.
    pub fn set_open_id(&mut self, metric: &str, id: i64) {
        if let Some(ev) = self
            .states
            .iter_mut()
            .filter_map(|st| st.open.as_mut())
            .find(|ev| ev.metric == metric)
        {
            ev.id = id;
        }
    }

    /// Ongoing events (for peak updates at persist time).
    pub fn open(&self) -> impl Iterator<Item = &Event> {
        self.states.iter().filter_map(|st| st.open.as_ref())
    }
}

/// Wires live samples into the SQLite history and the threshold event log.
#[derive(Debug)]
pub struct Recorder {
    store: Arc<MetricsStore>,
    eval: Evaluator,
    persist_every: Duration,
    cur: Bucket,
    window_start: Option<i64>,
}

impl Recorder {
    pub fn new(store: Arc<MetricsStore>, eval: Evaluator, persist_every: Duration) -> Self {
        Self {
            store,
            eval,
            persist_every,
            cur: Bucket::default(),
            window_start: None,
        }
    }

    pub async fn add(&mut self, s: &Sample) {
        let (opened, closed) = self.eval.observe(s);
        for ev in opened {
            match self.store.open_event(&ev).await {
                Ok(id) => self.eval.set_open_id(&ev.metric, id),
                Err(e) => error!(error = %e, "metrics: open event failed"),
            }
        }
        for ev in closed {
            if let Err(e) = self.store.update_event(&ev).await {
                error!(error = %e, "metrics: close event failed");
            }
        }

        let start = *self.window_start.get_or_insert(s.ts);
        self.cur.add(s);
        if elapsed(start, s.ts) < self.persist_every {
            return;
        }
        self.persist().await;
        self.window_start = Some(s.ts);
    }

    /// Writes the partial bucket and the peaks of ongoing events; called once at shutdown.
    pub async fn flush(&mut self) {
        if self.cur.is_empty() {
            self.update_open_events().await;
        } else {
            self.persist().await;
        }
    }

    async fn persist(&mut self) {
        if let Err(e) = self.store.insert(&self.cur.summary()).await {
            error!(error = %e, "metrics: persist failed");
        }
        self.update_open_events().await;
        self.cur = Bucket::default();
    }

    async fn update_open_events(&self) {
        for ev in self.eval.open() {
            if let Err(e) = self.store.update_event(ev).await {
                error!(error = %e, "metrics: update event failed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::types::{NetUsage, Usage};

    fn rule(metric: Metric, hysteresis: f64) -> Rule {
        Rule {
            metric,
            threshold: 90.0,
            hysteresis,
            sustain: Duration::from_secs(60),
            clear: Duration::from_secs(30),
        }
    }

    fn cpu(ts: i64, cpu_pct: f64) -> Sample {
        Sample {
            ts,
            cpu_pct,
            ..Default::default()
        }
    }

    #[test]
    fn evaluator_opens_after_sustain_and_closes_with_hysteresis() {
        let mut e = Evaluator::new(vec![rule(Metric::Cpu, 10.0)]);

        assert!(e.observe(&cpu(0, 95.0)).0.is_empty(), "opened before sustain elapsed");
        assert!(e.observe(&cpu(30, 50.0)).0.is_empty(), "dip must reset the sustain timer");
        e.observe(&cpu(40, 92.0));
        let (opened, _) = e.observe(&cpu(100, 97.0));
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].started_at, 40);

        assert!(e.observe(&cpu(110, 85.0)).1.is_empty(), "closed inside the hysteresis band");
        e.observe(&cpu(120, 70.0));
        assert!(e.observe(&cpu(140, 70.0)).1.is_empty(), "closed before the clear window elapsed");
        let (_, closed) = e.observe(&cpu(150, 60.0));
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].ended_at, Some(120));
        assert_eq!(closed[0].peak, 97.0);
        assert_eq!(e.open().count(), 0);
    }

    #[test]
    fn evaluator_works_at_idle_cadence() {
        let mut e = Evaluator::new(vec![rule(Metric::Disk, 2.0)]);
        let disk = |ts| Sample {
            ts,
            disk: Usage {
                pct: 95.0,
                ..Default::default()
            },
            ..Default::default()
        };
        e.observe(&disk(0));
        assert_eq!(e.observe(&disk(60)).0.len(), 1, "two idle samples 60s apart must open an event");
    }

    #[test]
    fn event_peak_includes_the_sustain_window() {
        let mut e = Evaluator::new(vec![rule(Metric::Cpu, 10.0)]);
        e.observe(&cpu(0, 100.0));
        let (opened, _) = e.observe(&cpu(60, 91.0));
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].peak, 100.0);
    }

    #[test]
    fn set_open_id_targets_the_ongoing_event() {
        let mut e = Evaluator::new(vec![rule(Metric::Cpu, 10.0)]);
        e.observe(&cpu(0, 95.0));
        e.observe(&cpu(60, 95.0));
        e.set_open_id("cpu", 7);
        assert_eq!(e.open().next().map(|ev| ev.id), Some(7));
    }

    #[test]
    fn bucket_summary_averages_levels_and_keeps_peaks() {
        let mut b = Bucket::default();
        b.add(&Sample {
            ts: 1,
            cpu_pct: 10.0,
            ram: Usage {
                pct: 40.0,
                ..Default::default()
            },
            net: NetUsage {
                rx_bps: 100.0,
                ..Default::default()
            },
            ..Default::default()
        });
        b.add(&Sample {
            ts: 2,
            cpu_pct: 30.0,
            ram: Usage {
                pct: 60.0,
                used: 6,
                ..Default::default()
            },
            net: NetUsage {
                rx_bps: 300.0,
                ..Default::default()
            },
            per_cpu_pct: vec![1.0],
            ..Default::default()
        });
        let s = b.summary();
        assert_eq!(s.ts, 2);
        assert_eq!((s.cpu_pct, s.cpu_max), (20.0, 30.0));
        assert_eq!((s.ram.pct, s.ram_max, s.ram.used), (50.0, 60.0, 6));
        assert_eq!((s.net.rx_bps, s.net.rx_max), (200.0, 300.0));
        assert!(s.per_cpu_pct.is_empty());
    }
}
