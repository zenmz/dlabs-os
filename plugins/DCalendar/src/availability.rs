//! The `dcalendar` agent card: model-free free/busy for project members (`dcalendar.availability`), and the all-day
//! bounds it shares with the presence block.

use super::{Occurrence, default_preferences, expand_event, row_to_event};
use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use dlabs_plugin_sdk::prelude::*;
use serde_json::{Map, Value, json};

pub const MAX_DAYS: i64 = 31;
pub const DEFAULT_DAYS: i64 = 7;
/// Under core's 64 KB `data` limit with room for the envelope.
const MAX_BYTES: usize = 60_000;
const EVENTS_SQL: &str = "SELECT id, uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date, tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator, ics_uid FROM dcalendar_events ORDER BY id";

/// Stored preferences over the defaults, known keys only.
#[must_use]
pub fn preferences() -> Value {
    let mut prefs = default_preferences();
    let stored = kv::get_json::<Value>("dcalendar.preferences").ok().flatten().unwrap_or(Value::Null);
    if let (Some(prefs), Some(stored)) = (prefs.as_object_mut(), stored.as_object()) {
        for (key, value) in stored {
            if prefs.contains_key(key) {
                prefs.insert(key.clone(), value.clone());
            }
        }
    }
    prefs
}

/// The owner's zone; the server has no browser, so "follow this browser" uses the zone the window last reported.
#[must_use]
pub fn owner_zone(prefs: &Value) -> Tz {
    [&prefs["timezone"], &prefs["detected_timezone"]].into_iter().find_map(|z| z.as_str()?.parse().ok()).unwrap_or(Tz::UTC)
}

fn local(date: NaiveDate, time: NaiveTime, zone: Tz) -> Option<i64> {
    zone.from_local_datetime(&date.and_time(time)).earliest().map(|t| t.timestamp())
}

fn midnight(date: Option<&str>, zone: Tz) -> Option<i64> {
    let date = NaiveDate::parse_from_str(date?.get(..10)?, "%Y-%m-%d").ok()?;
    local(date, NaiveTime::MIN, zone)
}

/// `[start, end)` in Unix seconds. All-day events span midnight to midnight in the zone they were created in; one
/// saved without a zone (stored as UTC) follows the owner's zone.
#[must_use]
pub fn bounds(occ: &Occurrence, owner: Tz) -> Option<(i64, i64)> {
    if occ.all_day {
        let zone = occ.tzid.parse::<Tz>().ok().filter(|z| *z != Tz::UTC).unwrap_or(owner);
        return Some((midnight(occ.start_date.as_deref(), zone)?, midnight(occ.end_date.as_deref(), zone)?));
    }
    let time = |s: &str| DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp());
    Some((time(&occ.start)?, time(&occ.end)?))
}

/// Occurrences touching `[from, to)`; expanded a day wider so all-day events of any zone are caught.
#[must_use]
pub fn occurrences(from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Occurrence> {
    let mut out = Vec::new();
    let (from, to) = (from - chrono::Duration::days(1), to + chrono::Duration::days(1));
    for row in db::query(EVENTS_SQL, &[]).unwrap_or_default() {
        expand_event(&row_to_event(&row), &from, &to, &mut out);
    }
    out
}

fn iso(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0).unwrap_or_default().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn parse(value: &Value) -> Option<DateTime<Utc>> {
    let s = value.as_str().filter(|s| !s.is_empty())?;
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .ok()
        .or_else(|| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(0, 0, 0)).map(|d| d.and_utc()))
}

/// The past is never answered and the span is at most 31 days.
#[must_use]
pub fn clip(from: &Value, to: &Value, now: DateTime<Utc>) -> (DateTime<Utc>, DateTime<Utc>) {
    let limit = now + chrono::Duration::days(MAX_DAYS);
    let start = parse(from).unwrap_or(now).clamp(now, limit);
    let end = parse(to).unwrap_or(now + chrono::Duration::days(DEFAULT_DAYS)).min(limit);
    (start, end.max(start))
}

fn outside_hours(start: DateTime<Utc>, end: DateTime<Utc>, prefs: &Value, zone: Tz) -> Vec<(i64, i64)> {
    let hours = &prefs["working_hours"];
    let hm = |v: &Value| NaiveTime::parse_from_str(v.as_str()?, "%H:%M").ok();
    let (mut day, last) = (start.with_timezone(&zone).date_naive(), end.timestamp());
    let mut out = Vec::new();
    while let Some(day_start) = local(day, NaiveTime::MIN, zone).filter(|s| *s < last) {
        let next_day = day.succ_opt().unwrap_or(day);
        let next = local(next_day, NaiveTime::MIN, zone).unwrap_or(day_start + 86_400);
        let today = &hours[day.weekday().num_days_from_sunday().to_string()];
        match (hm(&today["start"]), hm(&today["end"])) {
            (Some(ws), Some(we)) => {
                out.push((day_start, local(day, ws, zone).unwrap_or(day_start)));
                out.push((local(day, we, zone).unwrap_or(next), next));
            }
            _ => out.push((day_start, next)),
        }
        if next_day == day {
            break;
        }
        day = next_day;
    }
    out.into_iter().filter(|(s, e)| e > s).collect()
}

/// Sweeps the boundaries: focus beats busy beats outside_hours; touching or overlapping blocks of one kind merge.
fn merge(intervals: &[(i64, i64, &str)], from: i64, to: i64) -> Vec<Value> {
    let rank = |k: &str| match k {
        "focus" => 3,
        "busy" => 2,
        _ => 1,
    };
    let mut points: Vec<i64> = vec![from, to];
    points.extend(intervals.iter().flat_map(|(s, e, _)| [*s, *e]).filter(|t| *t > from && *t < to));
    points.sort_unstable();
    points.dedup();
    let mut blocks: Vec<(i64, i64, &str)> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let Some(kind) = intervals.iter().filter(|(s, e, _)| *s <= a && *e >= b).map(|i| i.2).max_by_key(|k| rank(k)) else { continue };
        match blocks.last_mut() {
            Some(last) if last.2 == kind && last.1 == a => last.1 = b,
            _ => blocks.push((a, b, kind)),
        }
    }
    blocks.into_iter().map(|(s, e, k)| json!({ "start": iso(s), "end": iso(e), "kind": k })).collect()
}

/// Drops the latest shared titles first, then the latest blocks, until the answer fits; the result says it was cut.
fn fit(mut data: Value) -> Value {
    while data.to_string().len() > MAX_BYTES {
        let key = if data["shared"].as_array().is_some_and(|s| !s.is_empty()) {
            "shared"
        } else if data["blocks"].as_array().is_some_and(|b| !b.is_empty()) {
            "blocks"
        } else {
            break;
        };
        if let Some(list) = data[key].as_array_mut() {
            list.pop();
        }
        data["truncated"] = json!(true);
    }
    data
}

fn shared_to(event: &Map<String, Value>, project: &Value) -> bool {
    event.get("visibility").and_then(Value::as_str) == Some("shared")
        && ["provider", "uid", "creator"].iter().all(|k| project[k].is_string() && event.get(&format!("project_{k}")) == Some(&project[k]))
}

/// The free/busy answer for `[from, to]` (`Availability::answer`): untitled merged blocks, titles only for events
/// shared to the asking project, the owner's presence and a manual focus span.
#[must_use]
pub fn answer(args: &Value, project: &Value, presence: &Value, now: DateTime<Utc>) -> Value {
    let prefs = preferences();
    let zone = owner_zone(&prefs);
    let (start, end) = clip(&args["from"], &args["to"], now);
    let (from_ts, to_ts) = (start.timestamp(), end.timestamp());
    let mut intervals: Vec<(i64, i64, &str)> = Vec::new();
    let mut shared = Vec::new();
    if end > start {
        let events: std::collections::HashMap<String, Map<String, Value>> = db::query("SELECT id, visibility, project_provider, project_uid, project_creator FROM dcalendar_events", &[])
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let fields = ["visibility", "project_provider", "project_uid", "project_creator"].iter().map(|k| ((*k).to_string(), json!(r.get(k)))).collect();
                (r.get("id").unwrap_or_default().to_string(), fields)
            })
            .collect();
        for occ in occurrences(start, end) {
            let Some((s, e)) = bounds(&occ, zone) else { continue };
            if e <= from_ts || s >= to_ts {
                continue;
            }
            if occ.show_as == "busy" || occ.show_as == "focus" {
                intervals.push((s, e, if occ.show_as == "focus" { "focus" } else { "busy" }));
            }
            if project.is_object() && events.get(&occ.id.to_string()).is_some_and(|ev| shared_to(ev, project)) {
                shared.push(json!({ "start": iso(s.max(from_ts)), "end": iso(e.min(to_ts)), "title": occ.title }));
            }
        }
        if let Some(until) = manual_focus(presence, &prefs, zone, now) {
            intervals.push((now.timestamp(), until, "focus"));
        }
        for (s, e) in outside_hours(start, end, &prefs, zone) {
            intervals.push((s, e, "outside_hours"));
        }
    }
    fit(json!({
        "range": { "from": iso(from_ts), "to": iso(to_ts) },
        "presence": presence["presence"].as_str().unwrap_or("online"),
        "blocks": merge(&intervals, from_ts, to_ts),
        "shared": shared,
    }))
}

/// A manual focus without an expiry lasts until the end of today's working hours (or one hour outside them).
fn manual_focus(presence: &Value, prefs: &Value, zone: Tz, now: DateTime<Utc>) -> Option<i64> {
    let manual = &presence["manual"];
    if manual["status"] != "focus" {
        return None;
    }
    if let Some(until) = parse(&manual["until"]) {
        return Some(until.timestamp());
    }
    let local_now = now.with_timezone(&zone);
    let hours = &prefs["working_hours"][local_now.weekday().num_days_from_sunday().to_string()];
    let work_end = hours["end"].as_str().and_then(|e| NaiveTime::parse_from_str(e, "%H:%M").ok()).and_then(|e| local(local_now.date_naive(), e, zone));
    Some(work_end.filter(|e| *e > now.timestamp()).unwrap_or(now.timestamp() + 3600))
}

#[must_use]
pub fn summary(data: &Value) -> String {
    let count = |kind: &str| data["blocks"].as_array().map_or(0, |b| b.iter().filter(|x| x["kind"] == kind).count());
    format!(
        "Free/busy {} to {} (UTC): presence {}; {} busy, {} focus, {} outside working hours; {} shared event(s).",
        data["range"]["from"].as_str().unwrap_or_default(),
        data["range"]["to"].as_str().unwrap_or_default(),
        data["presence"].as_str().unwrap_or_default(),
        count("busy"),
        count("focus"),
        count("outside_hours"),
        data["shared"].as_array().map_or(0, Vec::len),
    )
}

/// `dcalendar.availability` (`agent-mesh` extension): `{text, data}`.
///
/// # Errors
/// Unreadable input.
pub fn handle(raw: &str) -> Result<String, String> {
    let input: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let data = answer(&input["args"], &input["caller"]["project_ref"], &input["presence"], Utc::now());
    Ok(json!({ "text": summary(&data), "data": data }).to_string())
}
