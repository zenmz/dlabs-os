//! Crash-loop detection to stop runaway restarting of failing processes.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Policy to detect rapid failure loops within a moving time window.
#[derive(Debug, Clone)]
pub struct CrashLoopPolicy {
    /// Maximum restarts permitted within window.
    pub max_restarts: usize,
    /// Time window over which restarts are counted.
    pub window: Duration,
    restarts: VecDeque<Instant>,
}

impl Default for CrashLoopPolicy {
    fn default() -> Self {
        Self {
            max_restarts: 5,
            window: Duration::from_secs(60),
            restarts: VecDeque::new(),
        }
    }
}

impl CrashLoopPolicy {
    /// Creates a crash loop policy with custom threshold and window.
    pub fn new(max_restarts: usize, window: Duration) -> Self {
        Self {
            max_restarts,
            window,
            restarts: VecDeque::new(),
        }
    }

    /// Records a process failure/restart and returns true if crash loop limit is breached.
    pub fn record_failure(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.restarts.push_back(now);
        self.restarts.len() > self.max_restarts
    }

    /// Returns whether the process is currently in a crash loop.
    pub fn is_in_crashloop(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.restarts.len() > self.max_restarts
    }

    /// Total failures recorded in current active window.
    pub fn failure_count(&mut self, now: Instant) -> usize {
        self.prune(now);
        self.restarts.len()
    }

    /// Resets all failure history.
    pub fn reset(&mut self) {
        self.restarts.clear();
    }

    fn prune(&mut self, now: Instant) {
        while let Some(&first) = self.restarts.front() {
            if now.saturating_duration_since(first) > self.window {
                self.restarts.pop_front();
            } else {
                break;
            }
        }
    }
}
