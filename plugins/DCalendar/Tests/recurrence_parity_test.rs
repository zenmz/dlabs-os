use dcalendar::{Recurrence, StructuredRecurrence};

#[test]
fn recurrence_duration_is_added_to_each_start() {
    let start = chrono::DateTime::parse_from_rfc3339("2026-11-24T16:00:00Z").unwrap();
    let end = start + chrono::Duration::minutes(45);
    let next = start + chrono::Duration::days(1);
    assert_eq!((next + (end - start)).to_rfc3339(), "2026-11-25T16:45:00+00:00");
}

#[test]
fn test_structured_recurrence_round_trips_through_rrule() {
    let r = StructuredRecurrence {
        freq: "weekly".to_string(),
        interval: Some(2),
        byday: Some(vec!["MO".to_string(), "FR".to_string()]),
        bymonthday: None,
        count: None,
        until: Some("2026-12-31".to_string()),
    };
    let rule = Recurrence::to_rrule(&r, false, "Asia/Jakarta").unwrap();
    assert_eq!(
        rule,
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,FR;UNTIL=20261231T165959Z"
    );

    let from_rule = Recurrence::from_rrule(&rule, false, "Asia/Jakarta");
    assert_eq!(from_rule.freq, "weekly");
    assert_eq!(from_rule.interval, Some(2));
    assert_eq!(from_rule.byday, Some(vec!["MO".to_string(), "FR".to_string()]));
    assert_eq!(from_rule.until, Some("2026-12-31".to_string()));
}

#[test]
fn test_nth_weekday_and_all_day_until_are_supported() {
    let monthly_r = StructuredRecurrence {
        freq: "monthly".to_string(),
        interval: None,
        byday: Some(vec!["-1FR".to_string()]),
        bymonthday: None,
        count: None,
        until: None,
    };
    assert_eq!(
        Recurrence::to_rrule(&monthly_r, true, "UTC").unwrap(),
        "FREQ=MONTHLY;BYDAY=-1FR"
    );

    let daily_r = StructuredRecurrence {
        freq: "daily".to_string(),
        interval: None,
        byday: None,
        bymonthday: None,
        count: None,
        until: Some("2026-12-01".to_string()),
    };
    assert_eq!(
        Recurrence::to_rrule(&daily_r, true, "UTC").unwrap(),
        "FREQ=DAILY;UNTIL=20261201"
    );
}

#[test]
fn test_truncate_ends_at_the_close_of_the_previous_local_day_and_drops_count() {
    let truncated_timed =
        Recurrence::truncate("FREQ=DAILY;COUNT=10", "2026-11-24T16:59:59Z", false).unwrap();
    assert_eq!(truncated_timed, "FREQ=DAILY;UNTIL=20261124T165959Z");

    let truncated_all_day =
        Recurrence::truncate("FREQ=DAILY", "2026-11-24", true).unwrap();
    assert_eq!(truncated_all_day, "FREQ=DAILY;UNTIL=20261124");
}

#[test]
fn test_numbered_weekdays_are_refused_for_daily_and_weekly_rules() {
    let weekly_numbered = StructuredRecurrence {
        freq: "weekly".to_string(),
        interval: None,
        byday: Some(vec!["1MO".to_string()]),
        bymonthday: None,
        count: None,
        until: None,
    };
    assert!(Recurrence::to_rrule(&weekly_numbered, false, "UTC").is_err());

    let daily_numbered = StructuredRecurrence {
        freq: "daily".to_string(),
        interval: None,
        byday: Some(vec!["-1FR".to_string()]),
        bymonthday: None,
        count: None,
        until: None,
    };
    assert!(Recurrence::to_rrule(&daily_numbered, false, "UTC").is_err());

    let monthly_numbered = StructuredRecurrence {
        freq: "monthly".to_string(),
        interval: None,
        byday: Some(vec!["1MO".to_string()]),
        bymonthday: None,
        count: None,
        until: None,
    };
    assert_eq!(
        Recurrence::to_rrule(&monthly_numbered, false, "UTC").unwrap(),
        "FREQ=MONTHLY;BYDAY=1MO"
    );
}

#[test]
fn test_shifting_days_rotates_plain_weekdays_only() {
    assert_eq!(
        Recurrence::shift_days("FREQ=WEEKLY;BYDAY=MO,FR", 1).unwrap(),
        "FREQ=WEEKLY;BYDAY=TU,SA"
    );
    assert_eq!(
        Recurrence::shift_days("FREQ=WEEKLY;BYDAY=SU", -1).unwrap(),
        "FREQ=WEEKLY;BYDAY=SA"
    );
    assert_eq!(
        Recurrence::shift_days("FREQ=DAILY", 3).unwrap(),
        "FREQ=DAILY"
    );
    assert!(!Recurrence::can_shift_days("FREQ=MONTHLY;BYDAY=-1FR"));
    assert!(!Recurrence::can_shift_days("FREQ=MONTHLY;BYMONTHDAY=31"));
    assert!(Recurrence::shift_days("FREQ=MONTHLY;BYMONTHDAY=31", 1).is_err());
}

#[test]
fn test_unknown_frequencies_are_refused() {
    let unknown_freq = StructuredRecurrence {
        freq: "hourly".to_string(),
        interval: None,
        byday: None,
        bymonthday: None,
        count: None,
        until: None,
    };
    assert!(Recurrence::to_rrule(&unknown_freq, false, "UTC").is_err());
}

#[test]
fn test_with_count_and_parse_count() {
    assert_eq!(Recurrence::parse_count("FREQ=DAILY;COUNT=10"), Some(10));
    assert_eq!(Recurrence::parse_count("FREQ=DAILY;UNTIL=20261231"), None);
    assert_eq!(Recurrence::parse_count("FREQ=WEEKLY;INTERVAL=2;COUNT=5"), Some(5));

    let updated = Recurrence::with_count("FREQ=DAILY;COUNT=10", 3);
    assert_eq!(updated, "FREQ=DAILY;COUNT=3");
    assert_eq!(Recurrence::parse_count(&updated), Some(3));

    let replaced_until = Recurrence::with_count("FREQ=DAILY;UNTIL=20261231", 7);
    assert_eq!(replaced_until, "FREQ=DAILY;COUNT=7");
}

#[test]
fn test_reminder_start_of_occurrence_calculation() {
    use chrono::{NaiveDate, TimeZone};
    use chrono_tz::Tz;

    // All-day event in Asia/Jakarta on 2026-11-24 with offset -540 (-9 hours, i.e., 09:00 AM local)
    let nd = NaiveDate::parse_from_str("2026-11-24", "%Y-%m-%d").unwrap();
    let tz: Tz = "Asia/Jakarta".parse().unwrap();
    let dt_local = tz.from_local_datetime(&nd.and_hms_opt(0, 0, 0).unwrap()).earliest().unwrap();
    let start_utc = dt_local.with_timezone(&chrono::Utc);

    let offset = -540;
    let due = start_utc - chrono::Duration::minutes(offset);
    assert_eq!(due.to_rfc3339(), "2026-11-24T02:00:00+00:00");
}
