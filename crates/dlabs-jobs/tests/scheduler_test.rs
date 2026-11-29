#![allow(clippy::unwrap_used)]

use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use dlabs_jobs::{due, Cron, Overlap, Schedule};
use serde_json::json;
use std::collections::HashMap;

fn parse_time(s: &str) -> DateTime<Utc> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc()
}

fn next_str(expr: &str, from: &str) -> String {
    let cron = Cron::parse(expr).unwrap();
    let from_dt = parse_time(from);
    match cron.next(from_dt) {
        Some(dt) => dt.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => "(never)".to_string(),
    }
}

#[test]
fn test_next_crosses_boundary() {
    let cases = [
        ("*/5 * * * *", "2026-03-01 10:02:30", "2026-03-01 10:05:00"),
        ("* * * * *", "2026-03-01 10:02:59", "2026-03-01 10:03:00"),
        ("0 * * * *", "2026-03-01 10:00:00", "2026-03-01 11:00:00"),
        ("30 2 * * *", "2026-03-01 03:00:00", "2026-03-02 02:30:00"),
        ("0 0 1 * *", "2026-03-15 12:00:00", "2026-04-01 00:00:00"),
        ("0 0 1 1 *", "2026-06-01 00:00:00", "2027-01-01 00:00:00"),
        ("0 0 29 2 *", "2026-03-01 00:00:00", "2028-02-29 00:00:00"),
        ("0 9 * * 1", "2026-03-01 00:00:00", "2026-03-02 09:00:00"), // Monday
        ("15,45 * * * *", "2026-03-01 10:20:00", "2026-03-01 10:45:00"),
        ("0 8-10 * * *", "2026-03-01 10:30:00", "2026-03-02 08:00:00"),
        ("0 0 * * 0", "2026-03-02 00:00:00", "2026-03-08 00:00:00"), // Sunday 0
        ("0 0 * * 7", "2026-03-02 00:00:00", "2026-03-08 00:00:00"), // Sunday 7 == 0
    ];

    for (expr, from, expected) in cases {
        let actual = next_str(expr, from);
        assert_eq!(actual, expected, "Expression {expr} from {from}");
    }
}

#[test]
fn test_vixie_day_of_month_or_day_of_week() {
    // Both restricted: OR-ed
    assert_eq!(
        next_str("0 0 13 * 5", "2026-04-01 00:00:00"),
        "2026-04-03 00:00:00",
        "Friday that is not 13th"
    );
    assert_eq!(
        next_str("0 0 13 * 5", "2026-04-11 00:00:00"),
        "2026-04-13 00:00:00",
        "13th that is not Friday"
    );

    // Control case: only one restricted
    assert_eq!(
        next_str("0 0 13 * *", "2026-04-01 00:00:00"),
        "2026-04-13 00:00:00"
    );
    assert_eq!(
        next_str("0 0 * * 5", "2026-04-11 00:00:00"),
        "2026-04-17 00:00:00"
    );
}

#[test]
fn test_parse_cron_rejects() {
    let invalid = [
        ("* * * *", "needs 5 fields"),
        ("* * * * * *", "needs 5 fields"),
        ("60 * * * *", "outside range"),
        ("* 24 * * *", "outside range"),
        ("* * 0 * *", "outside range"),
        ("* * * 13 *", "outside range"),
        ("* * * * 8", "outside range"),
        ("* * * JAN *", "not a number"),
        ("0 0 * * MON", "not a number"),
        ("*/0 * * * *", "step"),
        ("10-5 * * * *", "reversed"),
        ("@daily", "needs 5 fields"),
    ];

    for (expr, fragment) in invalid {
        let res = Cron::parse(expr);
        assert!(res.is_err(), "Expected {expr} to be rejected");
        let err_msg = res.unwrap_err().to_string();
        assert!(
            err_msg.contains(fragment),
            "Expected err for {expr} containing {fragment:?}, got {err_msg:?}"
        );
    }
}

#[test]
fn test_schedule_that_never_fires_rejected() {
    let res = Cron::parse("0 0 30 2 *");
    assert!(res.is_err());
    let err_msg = res.unwrap_err().to_string();
    assert!(err_msg.contains("never fires"), "Got error: {err_msg}");

    // 29 February is accepted
    assert!(Cron::parse("0 0 29 2 *").is_ok());
}

#[test]
fn test_schedule_parse_defaults_and_validation() {
    let mut map = HashMap::new();
    map.insert("every".to_string(), json!("60s"));
    let sched = Schedule::parse_map(&map).unwrap();

    assert_eq!(sched.overlap, Overlap::Skip);
    assert_eq!(sched.timeout, Duration::hours(1));
    assert_eq!(sched.every, Some(Duration::seconds(60)));

    // Both cron and every -> error
    let mut bad_map = HashMap::new();
    bad_map.insert("cron".to_string(), json!("* * * * *"));
    bad_map.insert("every".to_string(), json!("60s"));
    assert!(Schedule::parse_map(&bad_map).is_err());

    // Neither -> error
    let empty_map = HashMap::new();
    assert!(Schedule::parse_map(&empty_map).is_err());

    // Unknown key -> error
    let mut foreign = HashMap::new();
    foreign.insert("every".to_string(), json!("60s"));
    foreign.insert("interval".to_string(), json!("30s"));
    assert!(Schedule::parse_map(&foreign).is_err());

    // Tighter than 1s -> error
    let mut tight = HashMap::new();
    tight.insert("every".to_string(), json!("500ms"));
    assert!(Schedule::parse_map(&tight).is_err());
}

#[test]
fn test_due_suppresses_missed_tick() {
    let mut map = HashMap::new();
    map.insert("every".to_string(), json!("60s"));
    let sched = Schedule::parse_map(&map).unwrap();

    let now = parse_time("2026-03-01 08:00:00");
    let lagging = now - Duration::hours(8);

    // Fires once
    let (should_fire, next_run) = due(now, Some(lagging), &sched);
    assert!(should_fire, "Overdue schedule must fire");

    let next_run = next_run.unwrap();
    assert!(next_run > now, "Next run must be ahead of now");
    assert_eq!(next_run - now, Duration::seconds(60));

    // Looping at same moment does NOT fire again
    let mut b = Some(lagging);
    let mut count = 0;
    for _ in 0..1000 {
        let (running, next_b) = due(now, b, &sched);
        b = next_b;
        if running {
            count += 1;
            continue;
        }
        break;
    }
    assert_eq!(count, 1, "Lagging tick must fire exactly once");
}

#[test]
fn test_registration_does_not_fire_immediately() {
    let mut map = HashMap::new();
    map.insert("every".to_string(), json!("60s"));
    let sched = Schedule::parse_map(&map).unwrap();

    let now = parse_time("2026-03-01 08:00:00");
    let (should_fire, next_run) = due(now, None, &sched);

    assert!(!should_fire, "New registration must not fire immediately");
    assert!(next_run.unwrap() > now);
}

#[test]
fn test_a_local_cron_fires_at_the_wall_clock_hour() {
    let map = HashMap::from([
        ("cron".to_string(), json!("0 8 * * *")),
        ("timezone".to_string(), json!("local")),
    ]);
    let schedule = Schedule::parse_map(&map).unwrap();
    assert!(schedule.local);
    let next = schedule.next(Utc::now()).unwrap();
    assert_eq!(next.with_timezone(&chrono::Local).format("%H:%M").to_string(), "08:00");

    // UTC keeps its meaning when the key is absent, and an unknown name is refused.
    let utc_map = HashMap::from([("cron".to_string(), json!("0 8 * * *"))]);
    assert!(!Schedule::parse_map(&utc_map).unwrap().local);
    let bad = HashMap::from([
        ("cron".to_string(), json!("0 8 * * *")),
        ("timezone".to_string(), json!("Asia/Jakarta")),
    ]);
    assert!(Schedule::parse_map(&bad).is_err());
}
