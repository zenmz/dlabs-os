//! Free/busy pieces that need no database: the owner's zone, all-day bounds, and range clipping (`CurrentBlockTest`,
//! `AvailabilityMeshTest`).

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use dcalendar::Occurrence;
use dcalendar::availability::{bounds, clip, owner_zone, summary};
use serde_json::json;

fn all_day(start: &str, end: &str, tzid: &str) -> Occurrence {
    Occurrence {
        id: 1,
        uuid: "u".into(),
        title: "Off".into(),
        notes: None,
        location: None,
        all_day: true,
        start: format!("{start}T00:00:00Z"),
        end: format!("{end}T00:00:00Z"),
        start_date: Some(start.into()),
        end_date: Some(end.into()),
        tzid: tzid.into(),
        rrule: None,
        show_as: "busy".into(),
        visibility: "private".into(),
        is_exception: false,
        original_start: None,
        reminders: Vec::new(),
    }
}

#[test]
fn the_owner_zone_prefers_the_chosen_then_the_detected_zone() {
    assert_eq!(owner_zone(&json!({ "timezone": "Asia/Jakarta", "detected_timezone": "Europe/Paris" })), Tz::Asia__Jakarta);
    assert_eq!(owner_zone(&json!({ "timezone": null, "detected_timezone": "Europe/Paris" })), Tz::Europe__Paris);
    assert_eq!(owner_zone(&json!({ "timezone": "Not/AZone" })), Tz::UTC);
}

#[test]
fn an_all_day_event_spans_local_midnights() {
    let jakarta = Utc.with_ymd_and_hms(2026, 11, 24, 17, 0, 0).unwrap().timestamp();
    let zoned = bounds(&all_day("2026-11-25", "2026-11-26", "UTC"), Tz::Asia__Jakarta).unwrap();
    assert_eq!(zoned, (jakarta, jakarta + 86_400), "an event stored as UTC follows the owner's zone");
    let own = bounds(&all_day("2026-11-25", "2026-11-26", "Europe/Paris"), Tz::Asia__Jakarta).unwrap();
    assert_eq!(own.0, Utc.with_ymd_and_hms(2026, 11, 24, 23, 0, 0).unwrap().timestamp(), "an event's own zone wins");
}

#[test]
fn the_range_never_reaches_into_the_past_or_beyond_31_days() {
    let now = Utc.with_ymd_and_hms(2026, 11, 24, 8, 0, 0).unwrap();
    let (start, end) = clip(&json!("2026-11-01T00:00:00Z"), &json!("2027-03-01T00:00:00Z"), now);
    assert_eq!((start, end), (now, now + chrono::Duration::days(31)));
    let (start, end) = clip(&json!(null), &json!(null), now);
    assert_eq!((start, end), (now, now + chrono::Duration::days(7)));
    let data = json!({ "range": { "from": "a", "to": "b" }, "presence": "online", "blocks": [{ "kind": "busy" }], "shared": [] });
    assert!(summary(&data).contains("1 busy, 0 focus"));
}
