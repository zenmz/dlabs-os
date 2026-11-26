//! Top-process table (by CPU and by resident memory), sampled only while a detail subscriber exists.

use crate::types::{round2, ProcInfo, ProcTop};
use std::cmp::Ordering;
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Number of rows in each top list.
pub const TOP_LIMIT: usize = 5;

#[derive(Debug)]
pub struct ProcSampler {
    sys: System,
    limit: usize,
    /// A refresh closer than this to the previous one reports no CPU delta.
    min_gap: Duration,
    prev_at: Option<Instant>,
}

impl ProcSampler {
    pub fn new(limit: usize, min_gap: Duration) -> Self {
        Self {
            sys: System::new(),
            limit,
            min_gap,
            prev_at: None,
        }
    }

    /// Drops the baseline so a window opened later does not get a CPU delta spanning the idle gap.
    pub fn reset(&mut self) {
        self.sys = System::new();
        self.prev_at = None;
    }

    /// Reads every process once; CPU deltas need a previous refresh at least `min_gap` ago.
    pub fn refresh(&mut self, now: Instant, ts: i64) -> ProcTop {
        let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
        if self.prev_at.is_none() {
            // sysinfo has no per-process CPU baseline until a process was read twice
            self.sys
                .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        }
        self.sys
            .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let have_prev = self.prev_at.is_some_and(|at| {
            let gap = now.saturating_duration_since(at);
            !gap.is_zero() && gap >= self.min_gap
        });
        self.prev_at = Some(now);

        let rows = self
            .sys
            .processes()
            .values()
            // Linux lists threads as tasks; processes the daemon may not inspect (other users) report no memory
            .filter(|p| p.thread_kind().is_none() && p.memory() > 0)
            .map(|p| ProcInfo {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu_pct: if have_prev {
                    round2(f64::from(p.cpu_usage()))
                } else {
                    0.0
                },
                rss: p.memory(),
            })
            .collect();
        build_top(rows, self.limit, have_prev, ts)
    }
}

/// Builds both top lists; `by_cpu` stays `None` until a CPU delta exists. Ties keep PID order.
pub fn build_top(rows: Vec<ProcInfo>, limit: usize, have_prev: bool, ts: i64) -> ProcTop {
    let by_cpu = have_prev.then(|| {
        top_by(&rows, limit, |a, b| {
            b.cpu_pct.total_cmp(&a.cpu_pct).then(a.pid.cmp(&b.pid))
        })
    });
    let by_mem = top_by(&rows, limit, |a, b| b.rss.cmp(&a.rss).then(a.pid.cmp(&b.pid)));
    ProcTop {
        ts,
        count: rows.len(),
        by_cpu,
        by_mem,
    }
}

fn top_by(
    rows: &[ProcInfo],
    limit: usize,
    order: impl Fn(&ProcInfo, &ProcInfo) -> Ordering,
) -> Vec<ProcInfo> {
    let mut refs: Vec<&ProcInfo> = rows.iter().collect();
    refs.sort_unstable_by(|a, b| order(a, b));
    refs.into_iter().take(limit).cloned().collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn row(pid: u32, cpu: f64, rss: u64) -> ProcInfo {
        ProcInfo {
            pid,
            name: format!("p{pid}"),
            cpu_pct: cpu,
            rss,
        }
    }

    #[test]
    fn top_lists_are_sorted_limited_and_cpu_waits_for_a_delta() {
        let rows = vec![row(3, 5.0, 10), row(1, 50.0, 30), row(2, 50.0, 20), row(4, 1.0, 40)];

        let first = build_top(rows.clone(), 2, false, 7);
        assert_eq!(first.count, 4);
        assert!(first.by_cpu.is_none(), "no CPU ranking without a previous refresh");
        let mem: Vec<u32> = first.by_mem.iter().map(|p| p.pid).collect();
        assert_eq!(mem, [4, 1]);

        let next = build_top(rows, 2, true, 8);
        let cpu: Vec<u32> = next.by_cpu.unwrap().iter().map(|p| p.pid).collect();
        assert_eq!(cpu, [1, 2], "ties keep PID order");
    }

    #[test]
    fn sampler_reports_cpu_only_after_min_gap() {
        let mut s = ProcSampler::new(TOP_LIMIT, Duration::from_millis(100));
        let first = s.refresh(Instant::now(), 1);
        assert!(first.count > 0 && first.by_cpu.is_none());
        assert!(first.by_mem.len() <= TOP_LIMIT && first.by_mem[0].rss > 0);

        let too_soon = s.refresh(Instant::now(), 1);
        assert!(too_soon.by_cpu.is_none());

        let busy_until = Instant::now() + Duration::from_millis(400);
        let mut spin = 0u64;
        while Instant::now() < busy_until {
            spin = std::hint::black_box(spin.wrapping_add(1));
        }
        let later = s.refresh(Instant::now(), 2);
        let by_cpu = later.by_cpu.expect("cpu ranking after min_gap");
        assert!(by_cpu[0].cpu_pct > 0.0, "a busy process must show CPU: {by_cpu:?}");

        s.reset();
        assert!(s.refresh(Instant::now(), 3).by_cpu.is_none());
    }
}
