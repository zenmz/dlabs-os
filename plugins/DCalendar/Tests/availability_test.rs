//! Free/busy pieces that need no database: the owner's zone, all-day bounds, and range clipping (`CurrentBlockTest`,
//! `AvailabilityMeshTest`).

use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use dcalendar::Occurrence;
use dcalendar::availability::{bounds, clip, handle_propose_slot, owner_zone, sanitize_proposal_title, summary};
use serde_json::{Value, json};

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

#[test]
fn propose_slot_strips_control_chars_and_places_refusal_summary_in_result() {
    assert_eq!(sanitize_proposal_title("  Team\x07\nSync\x1b  "), "Team Sync");
    assert_eq!(sanitize_proposal_title("\x00\x01\x7f"), "");

    let owner_refusal: Value = serde_json::from_str(
        &handle_propose_slot(&json!({
            "corr_id": "c-owner",
            "caller": { "is_owner": true, "peer": "p", "project_ref": null },
            "args": {}
        }).to_string())
        .unwrap(),
    )
    .unwrap();
    assert_eq!(owner_refusal["status"], "failed");
    assert!(owner_refusal.get("summary").is_none());
    assert!(owner_refusal["result"]["summary"].as_str().unwrap().contains("project members"));

    let empty_title: Value = serde_json::from_str(
        &handle_propose_slot(&json!({
            "corr_id": "c-ctrl",
            "caller": { "is_owner": false, "peer": "p", "project_ref": { "provider": "core", "uid": "u", "creator": "c" } },
            "args": { "title": "\x01\x02", "duration_minutes": 30, "candidates": [] }
        }).to_string())
        .unwrap(),
    )
    .unwrap();
    assert_eq!(empty_title["status"], "failed");
    assert!(empty_title["result"]["summary"].as_str().unwrap().contains("title"));
}
