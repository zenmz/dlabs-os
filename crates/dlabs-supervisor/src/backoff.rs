//! Exponential backoff calculation for process restarts.

use std::time::Duration;

/// Configuration for exponential backoff on process restart.
#[derive(Debug, Clone, PartialEq)]
pub struct BackoffPolicy {
    /// Minimum initial backoff delay.
    pub min: Duration,
    /// Maximum backoff delay cap.
    pub max: Duration,
    /// Multiplicative growth factor per restart.
    pub factor: f64,
    current: Duration,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            min: Duration::from_secs(1),
            max: Duration::from_secs(60),
            factor: 2.0,
            current: Duration::from_secs(1),
        }
    }
}

impl BackoffPolicy {
    /// Creates a new backoff policy with specified parameters.
    pub fn new(min: Duration, max: Duration, factor: f64) -> Self {
        let factor = if factor < 1.0 { 1.0 } else { factor };
        Self {
            min,
            max,
            factor,
            current: min,
        }
    }

    /// Returns the current delay to wait before restart and advances to the next step.
    pub fn next_delay(&mut self) -> Duration {
        let delay = self.current;
        let next_secs = (self.current.as_secs_f64() * self.factor).min(self.max.as_secs_f64());
        self.current = Duration::from_secs_f64(next_secs);
        delay
    }

    /// Resets backoff delay to the minimum.
    pub fn reset(&mut self) {
        self.current = self.min;
    }

    /// Returns current delay value without advancing.
    pub fn current_delay(&self) -> Duration {
        self.current
    }
}
