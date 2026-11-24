//! 5-field cron expression parser implementing the Vixie OR rule.

use crate::error::JobError;
use chrono::{DateTime, Datelike, Duration, TimeZone, Timelike, Utc};

const SEARCH_LIMIT_DAYS: i64 = 5 * 366;

/// Parsed 5-field cron expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    raw: String,
    minute: [bool; 60],
    hour: [bool; 24],
    day_of_month: [bool; 32], // index 1..31
    month: [bool; 13],        // index 1..12
    day_of_week: [bool; 7],   // 0 = Sunday
    day_of_month_all: bool,   // field is exactly "*"
    day_of_week_all: bool,    // field is exactly "*"
}

impl Cron {
    /// Parses a 5-field cron expression.
    ///
    /// Names (JAN, MON), 6 fields, and `@daily` shorthands are deliberately rejected.
    pub fn parse(s: &str) -> Result<Self, JobError> {
        let fields: Vec<&str> = s.split_whitespace().collect();
        if fields.len() != 5 {
            return Err(JobError::CronParse(format!(
                "needs 5 fields (minute hour day month weekday), got {}: {s:?}",
                fields.len()
            )));
        }

        let mut cron = Cron {
            raw: fields.join(" "),
            minute: [false; 60],
            hour: [false; 24],
            day_of_month: [false; 32],
            month: [false; 13],
            day_of_week: [false; 7],
            day_of_month_all: fields[2] == "*",
            day_of_week_all: fields[4] == "*",
        };

        // Parse minute (0..59)
        parse_field(fields[0], 0, 59, &mut cron.minute, |arr, n| {
            arr[n] = true;
        })
        .map_err(|e| JobError::CronParse(format!("field minute: {e}")))?;

        // Parse hour (0..23)
        parse_field(fields[1], 0, 23, &mut cron.hour, |arr, n| {
            arr[n] = true;
        })
        .map_err(|e| JobError::CronParse(format!("field hour: {e}")))?;

        // Parse day of month (1..31)
        parse_field(fields[2], 1, 31, &mut cron.day_of_month, |arr, n| {
            arr[n] = true;
        })
        .map_err(|e| JobError::CronParse(format!("field day of month: {e}")))?;

        // Parse month (1..12)
        parse_field(fields[3], 1, 12, &mut cron.month, |arr, n| {
            arr[n] = true;
        })
        .map_err(|e| JobError::CronParse(format!("field month: {e}")))?;

        // Parse day of week (0..7, where 7 maps to 0 Sunday)
        parse_field(fields[4], 0, 7, &mut cron.day_of_week, |arr, n| {
            arr[n % 7] = true;
        })
        .map_err(|e| JobError::CronParse(format!("field day of week: {e}")))?;

        // Validate that expression fires at least once from epoch 2000-01-01
        let test_epoch = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
        if cron.next(test_epoch).is_none() {
            return Err(JobError::CronParse(format!(
                "schedule.cron {:?} never fires — no date satisfies it",
                cron.raw
            )));
        }

        Ok(cron)
    }

    /// Evaluates if day matches according to the standard Vixie rule:
    /// When both day-of-month and day-of-week are restricted (not exactly "*"),
    /// they are OR-ed. When only one is restricted, that one applies.
    pub fn day_matches(&self, t: DateTime<Utc>) -> bool {
        let dom = self.day_of_month[t.day() as usize];
        let dow = self.day_of_week[t.weekday().num_days_from_sunday() as usize];

        match (self.day_of_month_all, self.day_of_week_all) {
            (true, true) => true,
            (true, false) => dow,
            (false, true) => dom,
            (false, false) => dom || dow,
        }
    }

    /// Computes the next firing strictly after `from`.
    /// Seconds and nanoseconds are dropped to zero.
    pub fn next(&self, from: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let limit = from + Duration::days(SEARCH_LIMIT_DAYS);

        // Start at next minute boundary
        let mut cur = Utc
            .with_ymd_and_hms(from.year(), from.month(), from.day(), from.hour(), from.minute(), 0)
            .single()?
            + Duration::minutes(1);

        while cur < limit {
            if !self.month[cur.month() as usize] {
                // Advance to 1st of next month
                let (next_year, next_month) = if cur.month() == 12 {
                    (cur.year() + 1, 1)
                } else {
                    (cur.year(), cur.month() + 1)
                };
                cur = Utc
                    .with_ymd_and_hms(next_year, next_month, 1, 0, 0, 0)
                    .single()?;
            } else if !self.day_matches(cur) {
                // Advance to start of next day
                cur = Utc
                    .with_ymd_and_hms(cur.year(), cur.month(), cur.day(), 0, 0, 0)
                    .single()?
                    + Duration::days(1);
            } else if !self.hour[cur.hour() as usize] {
                // Advance to start of next hour
                cur = Utc
                    .with_ymd_and_hms(cur.year(), cur.month(), cur.day(), cur.hour(), 0, 0)
                    .single()?
                    + Duration::hours(1);
            } else if !self.minute[cur.minute() as usize] {
                cur += Duration::minutes(1);
            } else {
                return Some(cur);
            }
        }

        None
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }
}

fn parse_field<T, F>(text: &str, min: usize, max: usize, target: &mut T, mut set_fn: F) -> Result<(), String>
where
    F: FnMut(&mut T, usize),
{
    if text.is_empty() {
        return Err("empty".to_string());
    }

    for part in text.split(',') {
        let (range_str, step) = if let Some((r, s)) = part.split_once('/') {
            let step_num: usize = s
                .parse()
                .map_err(|_| format!("step {s:?} in {part:?} must be an integer >= 1"))?;
            if step_num < 1 {
                return Err(format!("step {s:?} in {part:?} must be an integer >= 1"));
            }
            (r, step_num)
        } else {
            (part, 1)
        };

        let (start, end) = if range_str == "*" {
            (min, max)
        } else if let Some((a_str, b_str)) = range_str.split_once('-') {
            let a: usize = a_str
                .parse()
                .map_err(|_| format!("range {range_str:?} is not a number (names like JAN/MON are not accepted)"))?;
            let b: usize = b_str
                .parse()
                .map_err(|_| format!("range {range_str:?} is not a number (names like JAN/MON are not accepted)"))?;
            if a > b {
                return Err(format!("range {range_str:?} is reversed"));
            }
            (a, b)
        } else {
            let val: usize = range_str
                .parse()
                .map_err(|_| format!("{range_str:?} is not a number (names like JAN/MON are not accepted)"))?;
            (val, val)
        };

        if start < min || end > max {
            return Err(format!("{part:?} outside range {min}-{max}"));
        }

        let mut curr = start;
        while curr <= end {
            set_fn(target, curr);
            curr += step;
        }
    }

    Ok(())
}
