//! High-level schedule definition, interval parsing, and due execution decision.

use crate::error::JobError;
use crate::scheduler::cron::Cron;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Overlap execution policy for scheduled jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Overlap {
    #[default]
    Skip,
    Queue,
    Parallel,
}

/// A parsed schedule definition supporting either 5-field cron or fixed interval duration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub cron: Option<Cron>,
    pub every: Option<Duration>,
    pub overlap: Overlap,
    pub timeout: Duration,
    /// `cron` is read on the machine's wall clock instead of UTC, so "08:00" means 08:00 where the user is.
    pub local: bool,
}

impl Schedule {
    /// Parses a JSON map into a Schedule definition, rejecting unknown keys.
    pub fn parse_map(m: &HashMap<String, Value>) -> Result<Self, JobError> {
        let known = ["cron", "every", "overlap", "timeout", "timezone"];
        let mut unknown = Vec::new();
        for k in m.keys() {
            if !known.contains(&k.as_str()) {
                unknown.push(k.clone());
            }
        }
        if !unknown.is_empty() {
            unknown.sort();
            return Err(JobError::ScheduleParse(format!(
                "schedule has unknown key: {} (known: cron, every, overlap, timeout)",
                unknown.join(", ")
            )));
        }

        let has_cron = m.contains_key("cron");
        let has_every = m.contains_key("every");

        if has_cron && has_every {
            return Err(JobError::ScheduleParse(
                "schedule.cron and schedule.every both set — one of them would be unused".to_string(),
            ));
        }
        if !has_cron && !has_every {
            return Err(JobError::ScheduleParse(
                "schedule with neither cron nor every — nothing decides when it runs".to_string(),
            ));
        }

        let mut cron_opt = None;
        let mut every_opt = None;

        if let Some(c_val) = m.get("cron") {
            let s = c_val.as_str().ok_or_else(|| {
                JobError::ScheduleParse(
                    "schedule.cron must be a 5-field cron expression string".to_string(),
                )
            })?;
            let c = Cron::parse(s).map_err(|e| JobError::ScheduleParse(format!("schedule.cron: {e}")))?;
            cron_opt = Some(c);
        } else if let Some(e_val) = m.get("every") {
            let s = e_val.as_str().ok_or_else(|| {
                JobError::ScheduleParse(
                    "schedule.every must be a duration string (e.g. \"60s\", \"5m\")".to_string(),
                )
            })?;
            let dur = parse_duration_string(s)?;
            if dur < Duration::seconds(1) {
                return Err(JobError::ScheduleParse(
                    "schedule.every is tighter than one second — the scheduler ticks once per second"
                        .to_string(),
                ));
            }
            every_opt = Some(dur);
        }

        let mut overlap = Overlap::Skip;
        if let Some(o_val) = m.get("overlap") {
            let s = o_val.as_str().ok_or_else(|| {
                JobError::ScheduleParse("schedule.overlap must be string".to_string())
            })?;
            overlap = match s {
                "skip" => Overlap::Skip,
                "queue" => Overlap::Queue,
                "parallel" => Overlap::Parallel,
                other => {
                    return Err(JobError::ScheduleParse(format!(
                        "schedule.overlap {other:?} unknown (skip|queue|parallel)"
                    )));
                }
            };
        }

        let mut timeout = Duration::hours(1);
        if let Some(t_val) = m.get("timeout") {
            let s = t_val.as_str().ok_or_else(|| {
                JobError::ScheduleParse("schedule.timeout must be duration string".to_string())
            })?;
            let dur = parse_duration_string(s)?;
            if dur <= Duration::zero() {
                return Err(JobError::ScheduleParse(
                    "schedule.timeout must be greater than zero".to_string(),
                ));
            }
            timeout = dur;
        }

        let local = match m.get("timezone").and_then(Value::as_str) {
            None | Some("utc") => false,
            Some("local") => true,
            Some(other) => {
                return Err(JobError::ScheduleParse(format!(
                    "schedule.timezone {other:?} unknown (utc|local)"
                )));
            }
        };

        Ok(Schedule {
            cron: cron_opt,
            every: every_opt,
            overlap,
            timeout,
            local,
        })
    }

    /// Computes the next scheduled time strictly after `after`.
    pub fn next(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if let Some(ref c) = self.cron {
            if self.local { next_local(c, after) } else { c.next(after) }
        } else {
            self.every.as_ref().map(|e| after + *e)
        }
    }

    /// Computes the interval gap between consecutive runs.
    pub fn gap(&self, since: DateTime<Utc>) -> Duration {
        if let Some(e) = self.every {
            return e;
        }
        let a = self.next(since);
        let b = a.and_then(|t| self.next(t));
        match (a, b) {
            (Some(t1), Some(t2)) => t2 - t1,
            _ => Duration::zero(),
        }
    }

    /// Stable string representation of this schedule for fingerprinting and stamps.
    pub fn to_stable_string(&self) -> String {
        let spec = if let Some(ref c) = self.cron {
            format!("cron {}", c.as_str())
        } else if let Some(ref e) = self.every {
            format!("every {}s", e.num_seconds())
        } else {
            "?".to_string()
        };
        let tz = if self.local { ", tz=local" } else { "" };
        let overlap_str = match self.overlap {
            Overlap::Skip => "skip",
            Overlap::Queue => "queue",
            Overlap::Parallel => "parallel",
        };
        format!("{spec}{tz}, overlap={overlap_str}, timeout={}s", self.timeout.num_seconds())
    }
}

/// A cron slot on the machine's wall clock, converted back to UTC. A DST gap resolves to the earliest
/// instant that exists, so a daily job still runs once on the day the clock jumps.
fn next_local(cron: &Cron, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
    use chrono::{Local, NaiveDateTime, TimeZone};
    let wall = Utc.from_utc_datetime(&after.with_timezone(&Local).naive_local());
    let next_wall: NaiveDateTime = cron.next(wall)?.naive_utc();
    Local.from_local_datetime(&next_wall).earliest().map(|t| t.with_timezone(&Utc))
}

/// Evaluates if a unit should fire at `now` given its last scheduled slot `next_scheduled`.
///
/// Returns `(should_fire, new_next_schedule)`.
///
/// Suppresses missed tick storms:
/// If the machine was asleep or lagging, the unit fires exactly ONCE, and the next scheduled
/// firing is computed from `now` instead of advancing through every missed historical tick.
pub fn due(
    now: DateTime<Utc>,
    next_scheduled: Option<DateTime<Utc>>,
    schedule: &Schedule,
) -> (bool, Option<DateTime<Utc>>) {
    let Some(target) = next_scheduled else {
        // Initial registration: does NOT fire immediately, computes first schedule
        return (false, schedule.next(now));
    };

    if now < target {
        // Not yet due
        (false, Some(target))
    } else {
        // Due! Fire once, and reset forward from NOW.
        (true, schedule.next(now))
    }
}

fn parse_duration_string(s: &str) -> Result<Duration, JobError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(JobError::ScheduleParse("empty duration".to_string()));
    }

    if let Some(sec_str) = s.strip_suffix('s') {
        let sec: i64 = sec_str
            .parse()
            .map_err(|_| JobError::ScheduleParse(format!("not a valid duration: {s:?}")))?;
        Ok(Duration::seconds(sec))
    } else if let Some(min_str) = s.strip_suffix('m') {
        let min: i64 = min_str
            .parse()
            .map_err(|_| JobError::ScheduleParse(format!("not a valid duration: {s:?}")))?;
        Ok(Duration::minutes(min))
    } else if let Some(hr_str) = s.strip_suffix('h') {
        let hr: i64 = hr_str
            .parse()
            .map_err(|_| JobError::ScheduleParse(format!("not a valid duration: {s:?}")))?;
        Ok(Duration::hours(hr))
    } else if let Some(ms_str) = s.strip_suffix("ms") {
        let ms: i64 = ms_str
            .parse()
            .map_err(|_| JobError::ScheduleParse(format!("not a valid duration: {s:?}")))?;
        Ok(Duration::milliseconds(ms))
    } else {
        Err(JobError::ScheduleParse(format!("not a valid duration: {s:?}")))
    }
}
