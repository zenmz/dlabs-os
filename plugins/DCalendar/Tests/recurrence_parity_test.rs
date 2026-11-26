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

use chrono::{DateTime, Utc};
use dcalendar::{
    EventItem, claim_insert_response, count_occurrences_before, expand_event_with,
    is_occurrence_in_series, occurrence_key, start_of_occurrence,
};

fn timed_event(tzid: &str, starts_at: &str, ends_at: &str, rrule: Option<&str>) -> EventItem {
    EventItem {
        id: 1,
        uuid: "u-1".into(),
        title: "Timed".into(),
        notes: None,
        location: None,
        all_day: false,
        starts_at: Some(starts_at.into()),
        ends_at: Some(ends_at.into()),
        start_date: None,
        end_date: None,
        tzid: tzid.into(),
        rrule: rrule.map(str::to_string),
        show_as: "busy".into(),
        visibility: "private".into(),
        project_provider: None,
        project_uid: None,
        project_creator: None,
        ics_uid: None,
        reminders: vec![10],
    }
}

fn all_day_event(tzid: &str, start_date: &str, end_date: &str, rrule: Option<&str>) -> EventItem {
    EventItem {
        id: 2,
        uuid: "u-2".into(),
        title: "AllDay".into(),
        notes: None,
        location: None,
        all_day: true,
        starts_at: None,
        ends_at: None,
        start_date: Some(start_date.into()),
        end_date: Some(end_date.into()),
        tzid: tzid.into(),
        rrule: rrule.map(str::to_string),
        show_as: "free".into(),
        visibility: "private".into(),
        project_provider: None,
        project_uid: None,
        project_creator: None,
        ics_uid: None,
        reminders: vec![-540],
    }
}

fn expand_range(ev: &EventItem, from: &str, to: &str) -> Vec<dcalendar::Occurrence> {
    let from_dt = DateTime::parse_from_rfc3339(from).unwrap().with_timezone(&Utc);
    let to_dt = DateTime::parse_from_rfc3339(to).unwrap().with_timezone(&Utc);
    let mut out = Vec::new();
    expand_event_with(ev, &[], &from_dt, &to_dt, &mut out);
    out
}

#[test]
fn test_dst_recurrence_keeps_local_wall_clock_time() {
    // Europe/Amsterdam clocks fall back on 2026-10-25 (CEST +02 -> CET +01)
    let ams = timed_event(
        "Europe/Amsterdam",
        "2026-10-20T07:00:00Z", // 09:00 CEST
        "2026-10-20T07:30:00Z",
        Some("FREQ=DAILY"),
    );
    let ams_starts: Vec<String> = expand_range(&ams, "2026-10-24T00:00:00Z", "2026-10-27T00:00:00Z")
        .into_iter()
        .map(|o| o.start)
        .collect();
    assert_eq!(
        ams_starts,
        vec![
            "2026-10-24T07:00:00Z",
            "2026-10-25T08:00:00Z",
            "2026-10-26T08:00:00Z"
        ]
    );

    // America/New_York clocks spring forward on 2027-03-14 (EST -05 -> EDT -04)
    let ny = timed_event(
        "America/New_York",
        "2027-03-01T14:00:00Z", // 09:00 EST
        "2027-03-01T15:00:00Z",
        Some("FREQ=WEEKLY"),
    );
    let ny_starts: Vec<String> = expand_range(&ny, "2027-03-01T00:00:00Z", "2027-03-16T00:00:00Z")
        .into_iter()
        .map(|o| o.start)
        .collect();
    assert_eq!(
        ny_starts,
        vec![
            "2027-03-01T14:00:00Z",
            "2027-03-08T14:00:00Z",
            "2027-03-15T13:00:00Z"
        ]
    );

    // Non-UTC weekday selection: 2026-11-16 02:00 Asia/Jakarta is Sunday 19:00 UTC!
    // Must expand using Asia/Jakarta Monday/Wednesday/Friday.
    let jkt = timed_event(
        "Asia/Jakarta",
        "2026-11-15T19:00:00Z", // Monday 02:00 Asia/Jakarta
        "2026-11-15T19:30:00Z",
        Some("FREQ=WEEKLY;BYDAY=MO,WE,FR"),
    );
    let jkt_starts: Vec<String> = expand_range(&jkt, "2026-11-15T17:00:00Z", "2026-11-22T17:00:00Z")
        .into_iter()
        .map(|o| o.start)
        .collect();
    assert_eq!(
        jkt_starts,
        vec![
            "2026-11-15T19:00:00Z",
            "2026-11-17T19:00:00Z",
            "2026-11-19T19:00:00Z"
        ]
    );
}

#[test]
fn test_recurring_all_day_occurrences_have_distinct_start_dates_and_reminder_times() {
    let ev = all_day_event(
        "Asia/Jakarta",
        "2026-11-24",
        "2026-11-25",
        Some("FREQ=DAILY;COUNT=3"),
    );
    let occs = expand_range(&ev, "2026-11-24T00:00:00Z", "2026-11-28T00:00:00Z");
    assert_eq!(occs.len(), 3);

    let keys: Vec<String> = occs.iter().map(occurrence_key).collect();
    assert_eq!(keys, vec!["2026-11-24", "2026-11-25", "2026-11-26"]);

    let end_dates: Vec<Option<&str>> = occs.iter().map(|o| o.end_date.as_deref()).collect();
    assert_eq!(end_dates, vec![Some("2026-11-25"), Some("2026-11-26"), Some("2026-11-27")]);

    let dues: Vec<String> = occs
        .iter()
        .map(|o| {
            let start = start_of_occurrence(o).unwrap();
            (start - chrono::Duration::minutes(-540)).format("%Y-%m-%dT%H:%M:%SZ").to_string()
        })
        .collect();
    assert_eq!(
        dues,
        vec![
            "2026-11-24T02:00:00Z",
            "2026-11-25T02:00:00Z",
            "2026-11-26T02:00:00Z"
        ]
    );
}

#[test]
fn test_occurrence_membership_and_count_before_use_event_timezone() {
    let ev = timed_event(
        "Asia/Jakarta",
        "2026-11-15T19:00:00Z",
        "2026-11-15T20:00:00Z",
        Some("FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=5"),
    );
    assert!(is_occurrence_in_series(&ev, false, "2026-11-17T19:00:00Z"));
    assert!(!is_occurrence_in_series(&ev, false, "2026-11-16T19:00:00Z"));
    assert!(!is_occurrence_in_series(&ev, false, "not-a-timestamp"));
    assert_eq!(count_occurrences_before(&ev, "2026-11-19T19:00:00Z"), 2);
}

#[test]
fn test_claim_insert_response_handles_unique_conflict_as_taken() {
    let ok_res = claim_insert_response(Ok(1), "2026-11-24T06:50:05.000Z").unwrap();
    let ok_json: serde_json::Value = serde_json::from_slice(&ok_res.body).unwrap();
    assert_eq!(ok_json["claimed"], true);

    let dup_res = claim_insert_response(
        Err("UNIQUE constraint failed: dcalendar_reminder_deliveries.event_id".into()),
        "2026-11-24T06:50:05.000Z",
    )
    .unwrap();
    let dup_json: serde_json::Value = serde_json::from_slice(&dup_res.body).unwrap();
    assert_eq!(dup_json["claimed"], false);
    assert_eq!(dup_json["reason"], "taken");

    let err_res = claim_insert_response(Err("disk I/O error".into()), "2026-11-24T06:50:05.000Z");
    assert!(err_res.is_err());
}
