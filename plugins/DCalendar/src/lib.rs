#![allow(clippy::result_large_err, clippy::needless_borrow)]

pub mod availability;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use dlabs_plugin_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::str::FromStr;
use uuid::Uuid;

const MAX_RANGE_DAYS: i64 = 400;
const WEEKDAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

fn now_sec_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// ==========================================
// RECURRENCE HELPERS
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuredRecurrence {
    pub freq: String,
    pub interval: Option<u32>,
    pub byday: Option<Vec<String>>,
    pub bymonthday: Option<i32>,
    pub count: Option<u32>,
    pub until: Option<String>,
}

pub struct Recurrence;

impl Recurrence {
    pub fn to_rrule(
        r: &StructuredRecurrence,
        all_day: bool,
        _tzid: &str,
    ) -> Result<String, ApiError> {
        let freq = r.freq.to_lowercase();
        if !matches!(freq.as_str(), "daily" | "weekly" | "monthly" | "yearly") {
            return Err(ApiError::unprocessable(
                "invalid_freq",
                "Invalid recurrence frequency",
            ));
        }

        let mut parts = vec![format!("FREQ={}", freq.to_uppercase())];
        if let Some(interval) = r.interval
            && interval > 1
        {
            parts.push(format!("INTERVAL={interval}"));
        }
        if let Some(ref bydays) = r.byday {
            for day in bydays {
                let first = day.chars().next().unwrap_or(' ');
                if freq == "weekly" && (first.is_ascii_digit() || first == '-') {
                    return Err(ApiError::unprocessable(
                        "invalid_byday",
                        "Numbered weekdays not allowed for weekly",
                    ));
                }
                if freq == "daily" {
                    return Err(ApiError::unprocessable(
                        "invalid_byday",
                        "Byday not allowed for daily",
                    ));
                }
            }
            if !bydays.is_empty() {
                parts.push(format!("BYDAY={}", bydays.join(",")));
            }
        }
        if let Some(mday) = r.bymonthday {
            parts.push(format!("BYMONTHDAY={mday}"));
        }
        if let Some(count) = r.count {
            parts.push(format!("COUNT={count}"));
        } else if let Some(ref until) = r.until {
            let until_val = if all_day {
                until.replace('-', "").chars().take(8).collect::<String>()
            } else {
                format!(
                    "{}T165959Z",
                    until.replace('-', "").chars().take(8).collect::<String>()
                )
            };
            parts.push(format!("UNTIL={until_val}"));
        }

        Ok(parts.join(";"))
    }

    pub fn from_rrule(rrule_str: &str, _all_day: bool, _tzid: &str) -> StructuredRecurrence {
        let mut freq = String::new();
        let mut interval = None;
        let mut byday = None;
        let mut bymonthday = None;
        let mut count = None;
        let mut until = None;

        for part in rrule_str.split(';') {
            if let Some(f) = part.strip_prefix("FREQ=") {
                freq = f.to_lowercase();
            } else if let Some(iv) = part.strip_prefix("INTERVAL=") {
                interval = iv.parse().ok();
            } else if let Some(bd) = part.strip_prefix("BYDAY=") {
                byday = Some(bd.split(',').map(|s| s.to_string()).collect());
            } else if let Some(bmd) = part.strip_prefix("BYMONTHDAY=") {
                bymonthday = bmd.parse().ok();
            } else if let Some(c) = part.strip_prefix("COUNT=") {
                count = c.parse().ok();
            } else if let Some(u) = part.strip_prefix("UNTIL=") {
                let digits: String = u.chars().filter(|c| c.is_ascii_digit()).take(8).collect();
                if digits.len() == 8 {
                    until = Some(format!(
                        "{}-{}-{}",
                        &digits[0..4],
                        &digits[4..6],
                        &digits[6..8]
                    ));
                }
            }
        }

        StructuredRecurrence {
            freq,
            interval,
            byday,
            bymonthday,
            count,
            until,
        }
    }

    pub fn can_shift_days(rrule_str: &str) -> bool {
        if rrule_str.contains("BYMONTHDAY=") {
            return false;
        }
        for part in rrule_str.split(';') {
            if let Some(byday) = part.strip_prefix("BYDAY=") {
                for code in byday.split(',') {
                    if !matches!(code, "MO" | "TU" | "WE" | "TH" | "FR" | "SA" | "SU") {
                        return false;
                    }
                }
            }
        }
        true
    }

    pub fn shift_days(rrule_str: &str, days: i32) -> Result<String, ApiError> {
        if !Self::can_shift_days(rrule_str) {
            return Err(ApiError::unprocessable(
                "dcalendar::errors.invalid_rrule",
                "Cannot shift days for this recurrence rule",
            ));
        }
        if days == 0 {
            return Ok(rrule_str.to_string());
        }

        let mut parts = Vec::new();
        for part in rrule_str.split(';') {
            if let Some(byday) = part.strip_prefix("BYDAY=") {
                let shifted: Vec<String> = byday
                    .split(',')
                    .map(|code| {
                        let idx = WEEKDAYS.iter().position(|w| *w == code).unwrap_or(0);
                        let next_idx = (((idx as i32 + days) % 7 + 7) % 7) as usize;
                        WEEKDAYS[next_idx].to_string()
                    })
                    .collect();
                parts.push(format!("BYDAY={}", shifted.join(",")));
            } else {
                parts.push(part.to_string());
            }
        }
        Ok(parts.join(";"))
    }

    pub fn truncate(
        rrule_str: &str,
        split_date: &str,
        all_day: bool,
    ) -> Result<String, ApiError> {
        let mut parts = Vec::new();
        for part in rrule_str.split(';') {
            if part.starts_with("COUNT=") || part.starts_with("UNTIL=") {
                continue;
            }
            parts.push(part.to_string());
        }

        // Format UNTIL
        let until_str = if all_day {
            // "20261124"
            split_date.replace('-', "").chars().take(8).collect::<String>()
        } else {
            // RFC5545 format UTC e.g. "20261124T165959Z"
            if let Ok(dt) = DateTime::parse_from_rfc3339(split_date) {
                dt.with_timezone(&Utc).format("%Y%m%dT%H%M%SZ").to_string()
            } else {
                format!("{}T235959Z", split_date.replace('-', "").chars().take(8).collect::<String>())
            }
        };

        parts.push(format!("UNTIL={until_str}"));
        Ok(parts.join(";"))
    }

    pub fn with_count(rrule_str: &str, count: i64) -> String {
        let mut parts = Vec::new();
        for part in rrule_str.split(';') {
            if part.starts_with("COUNT=") || part.starts_with("UNTIL=") {
                continue;
            }
            parts.push(part.to_string());
        }
        parts.push(format!("COUNT={count}"));
        parts.join(";")
    }

    pub fn parse_count(rrule_str: &str) -> Option<i64> {
        for part in rrule_str.split(';') {
            if let Some(c) = part.strip_prefix("COUNT=") {
                if let Ok(n) = c.parse::<i64>() {
                    return Some(n);
                }
            }
        }
        None
    }
}

// ==========================================
// MODELS
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventItem {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub notes: Option<String>,
    pub location: Option<String>,
    pub all_day: bool,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub tzid: String,
    pub rrule: Option<String>,
    pub show_as: String,
    pub visibility: String,
    pub project_provider: Option<String>,
    pub project_uid: Option<String>,
    pub project_creator: Option<String>,
    pub ics_uid: Option<String>,
    pub reminders: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Occurrence {
    pub id: i64,
    pub uuid: String,
    pub title: String,
    pub notes: Option<String>,
    pub location: Option<String>,
    pub all_day: bool,
    pub start: String,
    pub end: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub tzid: String,
    pub rrule: Option<String>,
    pub show_as: String,
    pub visibility: String,
    pub is_exception: bool,
    pub original_start: Option<String>,
    pub reminders: Vec<i64>,
}

fn row_to_event(row: &db::DbRow) -> EventItem {
    let id: i64 = row.get("id").and_then(|s| s.parse().ok()).unwrap_or_default();
    let uuid = row.get("uuid").unwrap_or_default().to_string();
    let title = row.get("title").unwrap_or_default().to_string();
    let notes = row.get("notes").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let location = row.get("location").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let all_day = row.get("all_day").map(|s| s == "1" || s.eq_ignore_ascii_case("true")).unwrap_or(false);
    let starts_at = row.get("starts_at").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let ends_at = row.get("ends_at").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let start_date = row.get("start_date").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let end_date = row.get("end_date").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let tzid = row.get("tzid").unwrap_or("UTC").to_string();
    let rrule = row.get("rrule").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let show_as = row.get("show_as").unwrap_or("busy").to_string();
    let visibility = row.get("visibility").unwrap_or("private").to_string();
    let project_provider = row.get("project_provider").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let project_uid = row.get("project_uid").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let project_creator = row.get("project_creator").filter(|s| !s.is_empty()).map(|s| s.to_string());
    let ics_uid = row.get("ics_uid").filter(|s| !s.is_empty()).map(|s| s.to_string());

    let mut reminders = Vec::new();
    let rem_sql = "SELECT offset_minutes FROM dcalendar_reminders WHERE event_id = ? ORDER BY offset_minutes";
    let id_str = id.to_string();
    if let Ok(rows) = db::query(rem_sql, &[&id_str]) {
        for r in rows {
            if let Some(m) = r.get("offset_minutes").and_then(|s| s.parse().ok()) {
                reminders.push(m);
            }
        }
    }

    EventItem {
        id,
        uuid,
        title,
        notes,
        location,
        all_day,
        starts_at,
        ends_at,
        start_date,
        end_date,
        tzid,
        rrule,
        show_as,
        visibility,
        project_provider,
        project_uid,
        project_creator,
        ics_uid,
        reminders,
    }
}

// ==========================================
// OCCURRENCE EXPANDER
// ==========================================

fn format_occ_key(all_day: bool, dt: DateTime<Utc>) -> String {
    if all_day {
        dt.format("%Y-%m-%d").to_string()
    } else {
        dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    }
}

fn event_start_and_duration(event: &EventItem) -> Option<(DateTime<Utc>, chrono::Duration)> {
    if event.all_day {
        let s_str = event.start_date.as_deref()?;
        let sd = NaiveDate::parse_from_str(s_str, "%Y-%m-%d").ok()?;
        let start_utc = DateTime::from_naive_utc_and_offset(sd.and_hms_opt(0, 0, 0)?, Utc);
        let days = event
            .end_date
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .map(|ed| (ed - sd).num_days().max(1))
            .unwrap_or(1);
        Some((start_utc, chrono::Duration::days(days)))
    } else {
        let s_str = event.starts_at.as_deref()?;
        let start_utc = DateTime::parse_from_rfc3339(s_str).ok()?.with_timezone(&Utc);
        let duration = event
            .ends_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|e| e.with_timezone(&Utc).signed_duration_since(start_utc))
            .unwrap_or_else(chrono::Duration::zero);
        Some((start_utc, duration))
    }
}

fn normalize_rrule_until(rrule_str: &str) -> String {
    rrule_str
        .split(';')
        .map(|part| {
            if let Some(u) = part.strip_prefix("UNTIL=")
                && u.len() == 8
                && u.bytes().all(|b| b.is_ascii_digit())
            {
                return format!("UNTIL={u}T235959Z");
            }
            part.to_string()
        })
        .collect::<Vec<_>>()
        .join(";")
}

pub fn build_rrule_set(
    event: &EventItem,
    rrule_str: &str,
) -> Option<(rrule::RRuleSet, chrono::Duration)> {
    let (dt_start, duration) = event_start_and_duration(event)?;
    let dtstart_line = if event.all_day {
        format!("DTSTART;TZID=UTC:{}T000000", dt_start.format("%Y%m%d"))
    } else {
        let tz: Tz = event.tzid.parse().unwrap_or(Tz::UTC);
        let local = dt_start.with_timezone(&tz);
        format!("DTSTART;TZID={}:{}", tz.name(), local.format("%Y%m%dT%H%M%S"))
    };
    let normalized = normalize_rrule_until(rrule_str);
    let full_rrule = format!("{dtstart_line}\nRRULE:{normalized}");
    let rrule_set = rrule::RRuleSet::from_str(&full_rrule).ok()?;
    Some((rrule_set, duration))
}

fn row_field<'a>(row: &'a db::DbRow, key: &str) -> Option<&'a str> {
    row.get(key).filter(|s| !s.is_empty())
}

pub fn expand_event_with(
    event: &EventItem,
    exceptions: &[db::DbRow],
    from_dt: &DateTime<Utc>,
    to_dt: &DateTime<Utc>,
    out: &mut Vec<Occurrence>,
) {
    if let Some(ref rrule_str) = event.rrule {
        let Some((rrule_set, duration)) = build_rrule_set(event, rrule_str) else {
            return;
        };
        for occ_time in rrule_set.into_iter().take(1000) {
            let occ_utc: DateTime<Utc> = occ_time.with_timezone(&Utc);
            if occ_utc >= *to_dt {
                break;
            }
            if occ_utc + duration <= *from_dt {
                continue;
            }
            let orig_start_key = format_occ_key(event.all_day, occ_utc);
            let mut is_cancelled = false;
            let mut title = event.title.clone();
            let mut notes = event.notes.clone();
            let mut location = event.location.clone();
            let mut occ_start = orig_start_key.clone();
            let mut occ_end = format_occ_key(event.all_day, occ_utc + duration);
            let mut is_exception = false;
            for ex in exceptions {
                if ex.get("original_start") == Some(orig_start_key.as_str()) {
                    is_exception = true;
                    if ex
                        .get("cancelled")
                        .is_some_and(|s| s == "1" || s == "true")
                    {
                        is_cancelled = true;
                        break;
                    }
                    if let Some(t) = row_field(ex, "title") {
                        title = t.to_string();
                    }
                    if let Some(n) = ex.get("notes") {
                        notes = Some(n.to_string());
                    }
                    if let Some(l) = ex.get("location") {
                        location = Some(l.to_string());
                    }
                    if event.all_day {
                        if let Some(sd) = row_field(ex, "start_date") {
                            occ_start = sd.to_string();
                        }
                        if let Some(ed) = row_field(ex, "end_date") {
                            occ_end = ed.to_string();
                        }
                    } else {
                        if let Some(sa) = row_field(ex, "starts_at") {
                            occ_start = sa.to_string();
                        }
                        if let Some(ea) = row_field(ex, "ends_at") {
                            occ_end = ea.to_string();
                        }
                    }
                }
            }
            if !is_cancelled {
                let (start_date, end_date) = if event.all_day {
                    (Some(occ_start.clone()), Some(occ_end.clone()))
                } else {
                    (None, None)
                };
                out.push(Occurrence {
                    id: event.id,
                    uuid: event.uuid.clone(),
                    title,
                    notes,
                    location,
                    all_day: event.all_day,
                    start: occ_start,
                    end: occ_end,
                    start_date,
                    end_date,
                    tzid: event.tzid.clone(),
                    rrule: event.rrule.clone(),
                    show_as: event.show_as.clone(),
                    visibility: event.visibility.clone(),
                    is_exception,
                    original_start: Some(orig_start_key),
                    reminders: event.reminders.clone(),
                });
            }
        }
    } else {
        if let Some((start_utc, duration)) = event_start_and_duration(event)
            && (start_utc + duration <= *from_dt || start_utc >= *to_dt)
        {
            return;
        }
        let start_str = if event.all_day {
            event.start_date.clone().unwrap_or_default()
        } else {
            event.starts_at.clone().unwrap_or_default()
        };
        let end_str = if event.all_day {
            event.end_date.clone().unwrap_or_default()
        } else {
            event.ends_at.clone().unwrap_or_default()
        };
        out.push(Occurrence {
            id: event.id,
            uuid: event.uuid.clone(),
            title: event.title.clone(),
            notes: event.notes.clone(),
            location: event.location.clone(),
            all_day: event.all_day,
            start: start_str,
            end: end_str,
            start_date: event.start_date.clone(),
            end_date: event.end_date.clone(),
            tzid: event.tzid.clone(),
            rrule: None,
            show_as: event.show_as.clone(),
            visibility: event.visibility.clone(),
            is_exception: false,
            original_start: None,
            reminders: event.reminders.clone(),
        });
    }
}

fn expand_event(
    event: &EventItem,
    from_dt: &DateTime<Utc>,
    to_dt: &DateTime<Utc>,
    out: &mut Vec<Occurrence>,
) {
    let exceptions_sql = "SELECT original_start, cancelled, title, notes, location, starts_at, ends_at, start_date, end_date FROM dcalendar_event_exceptions WHERE event_id = ?";
    let id_str = event.id.to_string();
    let exceptions = db::query(exceptions_sql, &[&id_str]).unwrap_or_default();
    expand_event_with(event, &exceptions, from_dt, to_dt, out);
}

// ==========================================
// ROUTE HANDLERS
// ==========================================

/// GET /events?from=&to=
fn list_events(req: Request) -> Result<Response, ApiError> {
    let query = req.query_params();
    let from_s = query.get("from").ok_or_else(|| {
        ApiError::unprocessable("dcalendar::errors.missing_from", "Missing 'from' parameter")
    })?;
    let to_s = query.get("to").ok_or_else(|| {
        ApiError::unprocessable("dcalendar::errors.missing_to", "Missing 'to' parameter")
    })?;

    let from_dt = DateTime::parse_from_rfc3339(from_s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::unprocessable("invalid_from", "Invalid 'from' timestamp"))?;
    let to_dt = DateTime::parse_from_rfc3339(to_s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|_| ApiError::unprocessable("invalid_to", "Invalid 'to' timestamp"))?;

    let diff_days = (to_dt - from_dt).num_days();
    if diff_days > MAX_RANGE_DAYS {
        return Err(ApiError::unprocessable(
            "dcalendar::errors.range_too_long",
            format!("Date range exceeds {MAX_RANGE_DAYS} days"),
        ));
    }

    let rows = db::query(
        "SELECT id, uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date, tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator, ics_uid FROM dcalendar_events ORDER BY id",
        &[],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let mut occurrences = Vec::new();
    for r in rows {
        let ev = row_to_event(&r);
        expand_event(&ev, &from_dt, &to_dt, &mut occurrences);
    }

    Ok(Response::json(&json!({ "occurrences": occurrences })))
}

#[derive(Debug, Deserialize)]
pub struct CreateEventPayload {
    pub title: String,
    pub notes: Option<String>,
    pub location: Option<String>,
    pub all_day: Option<bool>,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub tzid: Option<String>,
    pub rrule: Option<String>,
    pub show_as: Option<String>,
    pub visibility: Option<String>,
    pub project_provider: Option<String>,
    pub project_uid: Option<String>,
    pub project_creator: Option<String>,
    pub reminders: Option<Vec<i64>>,
}

/// POST /events
fn create_event(req: Request) -> Result<Response, ApiError> {
    let payload: CreateEventPayload = req.json()?;
    let event_uuid = Uuid::new_v4().to_string();
    let all_day = payload.all_day.unwrap_or(false);
    let all_day_str = if all_day { "1" } else { "0" };
    let tzid = payload.tzid.as_deref().unwrap_or("UTC");
    let show_as = payload.show_as.as_deref().unwrap_or("busy");
    let visibility = payload.visibility.as_deref().unwrap_or("private");
    let created_at = now_sec_iso();

    let sql = r#"
        INSERT INTO dcalendar_events (
            uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date,
            tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator,
            created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    "#;

    let notes = payload.notes.as_deref().unwrap_or("");
    let location = payload.location.as_deref().unwrap_or("");
    let starts_at = payload.starts_at.as_deref().unwrap_or("");
    let ends_at = payload.ends_at.as_deref().unwrap_or("");
    let start_date = payload.start_date.as_deref().unwrap_or("");
    let end_date = payload.end_date.as_deref().unwrap_or("");
    let rrule = payload.rrule.as_deref().unwrap_or("");
    let p_provider = payload.project_provider.as_deref().unwrap_or("");
    let p_uid = payload.project_uid.as_deref().unwrap_or("");
    let p_creator = payload.project_creator.as_deref().unwrap_or("");

    db::execute(
        sql,
        &[
            &event_uuid,
            &payload.title,
            notes,
            location,
            all_day_str,
            starts_at,
            ends_at,
            start_date,
            end_date,
            tzid,
            rrule,
            show_as,
            visibility,
            p_provider,
            p_uid,
            p_creator,
            &created_at,
            &created_at,
        ],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    // Get inserted id
    let id_row = db::query("SELECT id FROM dcalendar_events WHERE uuid = ?", &[&event_uuid])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let event_id: i64 = id_row
        .first()
        .and_then(|r| r.get("id"))
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();

    // Insert reminders
    if let Some(rems) = payload.reminders {
        let ev_id_str = event_id.to_string();
        for r in rems {
            let offset_str = r.to_string();
            let _ = db::execute(
                "INSERT INTO dcalendar_reminders (event_id, offset_minutes) VALUES (?, ?)",
                &[&ev_id_str, &offset_str],
            );
        }
    }

    let mut res = Response::json(&json!({
        "event": {
            "id": event_id,
            "uuid": event_uuid
        }
    }));
    res.status = 201;
    Ok(res)
}

#[derive(Debug, Deserialize)]
pub struct UpdateEventPayload {
    pub title: Option<String>,
    pub notes: Option<String>,
    pub location: Option<String>,
    pub all_day: Option<bool>,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub tzid: Option<String>,
    pub rrule: Option<String>,
    pub show_as: Option<String>,
    pub visibility: Option<String>,
    pub scope: Option<String>,
    pub original_start: Option<String>,
    pub reminders: Option<Vec<i64>>,
}

fn get_event_by_id(event_id: i64) -> Result<Option<EventItem>, ApiError> {
    let id_str = event_id.to_string();
    let rows = db::query(
        "SELECT id, uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date, tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator, ics_uid FROM dcalendar_events WHERE id = ?",
        &[&id_str],
    ).map_err(|e| ApiError::internal("db_error", e))?;
    Ok(rows.first().map(row_to_event))
}

fn is_first_occurrence(event: &EventItem, original_start: &str) -> bool {
    let first_key = if event.all_day {
        event.start_date.as_deref().unwrap_or_default().to_string()
    } else {
        event.starts_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&Utc).to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .unwrap_or_default()
    };
    original_start == first_key
}

fn parse_occ_key_utc(all_day: bool, key: &str) -> Option<DateTime<Utc>> {
    if all_day {
        if key.len() != 10 {
            return None;
        }
        let nd = NaiveDate::parse_from_str(key, "%Y-%m-%d").ok()?;
        Some(DateTime::from_naive_utc_and_offset(nd.and_hms_opt(0, 0, 0)?, Utc))
    } else {
        if key.len() != 20 || !key.ends_with('Z') {
            return None;
        }
        DateTime::parse_from_rfc3339(key).ok().map(|dt| dt.with_timezone(&Utc))
    }
}

pub fn is_occurrence_in_series(event: &EventItem, has_exception: bool, key: &str) -> bool {
    let Some(key_dt) = parse_occ_key_utc(event.all_day, key) else {
        return false;
    };
    if has_exception {
        return true;
    }
    let Some(ref rrule_str) = event.rrule else {
        return is_first_occurrence(event, key);
    };
    let Some((rrule_set, _)) = build_rrule_set(event, rrule_str) else {
        return false;
    };
    let max_dt = key_dt + chrono::Duration::seconds(1);
    for occ_time in rrule_set.into_iter().take(2000) {
        let occ_utc: DateTime<Utc> = occ_time.with_timezone(&Utc);
        if format_occ_key(event.all_day, occ_utc) == key {
            return true;
        }
        if occ_utc > max_dt {
            break;
        }
    }
    false
}

fn assert_occurrence(event: &EventItem, scope: &str, original_start: Option<&str>) -> Result<(), ApiError> {
    if scope == "all" && original_start.is_none_or(|s| s.is_empty()) {
        return Ok(());
    }
    let Some(key) = original_start.filter(|s| !s.is_empty()) else {
        return Err(ApiError::unprocessable("invalid_occurrence", "original_start is required for this scope"));
    };
    let id_str = event.id.to_string();
    let has_exception = !db::query(
        "SELECT 1 FROM dcalendar_event_exceptions WHERE event_id = ? AND original_start = ?",
        &[&id_str, key],
    )
    .unwrap_or_default()
    .is_empty();
    if !is_occurrence_in_series(event, has_exception, key) {
        return Err(ApiError::unprocessable("invalid_occurrence", "original_start is not a valid occurrence of this series"));
    }
    Ok(())
}

pub fn count_occurrences_before(event: &EventItem, split_start: &str) -> i64 {
    let Some(ref rrule_str) = event.rrule else {
        return 0;
    };
    let Some((rrule_set, _)) = build_rrule_set(event, rrule_str) else {
        return 0;
    };
    let Some(split_dt) = parse_occ_key_utc(event.all_day, split_start) else {
        return 0;
    };
    let mut count = 0;
    for occ_time in rrule_set.into_iter().take(2000) {
        let occ_utc: DateTime<Utc> = occ_time.with_timezone(&Utc);
        if occ_utc < split_dt {
            count += 1;
        } else {
            break;
        }
    }
    count
}

fn prepare_truncated_rrule(event: &EventItem, original_start: &str) -> Result<Option<String>, ApiError> {
    let Some(ref rrule_str) = event.rrule else {
        return Ok(None);
    };
    let until_arg = if event.all_day {
        let nd = NaiveDate::parse_from_str(original_start, "%Y-%m-%d")
            .map_err(|_| ApiError::unprocessable("invalid_occurrence", "Malformed original_start for all_day event"))?;
        let prev = nd - chrono::Duration::days(1);
        prev.format("%Y-%m-%d").to_string()
    } else {
        let dt = DateTime::parse_from_rfc3339(original_start)
            .map_err(|_| ApiError::unprocessable("invalid_occurrence", "Malformed original_start for timed event"))?
            .with_timezone(&Utc);
        let tz: Tz = event.tzid.parse().unwrap_or(Tz::UTC);
        let dt_local = dt.with_timezone(&tz);
        let prev_date = dt_local.date_naive() - chrono::Duration::days(1);
        let prev_eod = prev_date.and_hms_opt(23, 59, 59).unwrap_or_default();
        let until_utc = tz
            .from_local_datetime(&prev_eod)
            .earliest()
            .map(|dt| dt.with_timezone(&Utc))
            .unwrap_or_else(|| DateTime::from_naive_utc_and_offset(prev_eod, Utc));
        until_utc.format("%Y-%m-%dT%H:%M:%SZ").to_string()
    };
    Ok(Some(Recurrence::truncate(rrule_str, &until_arg, event.all_day)?))
}

fn apply_truncation(event_id: i64, new_rrule: Option<&str>, original_start: &str, now: &str) -> Result<(), ApiError> {
    let Some(rrule) = new_rrule else {
        return Ok(());
    };
    let id_str = event_id.to_string();
    db::execute(
        "UPDATE dcalendar_events SET rrule = ?, updated_at = ? WHERE id = ?",
        &[rrule, now, &id_str],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;
    db::execute(
        "DELETE FROM dcalendar_event_exceptions WHERE event_id = ? AND original_start >= ?",
        &[&id_str, original_start],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;
    Ok(())
}

fn truncate_before(event: &EventItem, original_start: &str, now: &str) -> Result<(), ApiError> {
    let new_rrule = prepare_truncated_rrule(event, original_start)?;
    apply_truncation(event.id, new_rrule.as_deref(), original_start, now)
}

fn update_all_occurrences(
    event_id: i64,
    event: &EventItem,
    payload: &UpdateEventPayload,
    now: &str,
) -> Result<Response, ApiError> {
    let id_str = event_id.to_string();
    let all_day = payload.all_day.map(|v| if v { "1" } else { "0" });
    let updates = [
        ("title", payload.title.as_deref()), ("notes", payload.notes.as_deref()),
        ("location", payload.location.as_deref()), ("all_day", all_day),
        ("starts_at", payload.starts_at.as_deref()), ("ends_at", payload.ends_at.as_deref()),
        ("start_date", payload.start_date.as_deref()), ("end_date", payload.end_date.as_deref()),
        ("tzid", payload.tzid.as_deref()), ("rrule", payload.rrule.as_deref()),
        ("show_as", payload.show_as.as_deref()), ("visibility", payload.visibility.as_deref()),
    ];
    let timing_changed = payload.starts_at.is_some() || payload.ends_at.is_some()
        || payload.start_date.is_some() || payload.end_date.is_some()
        || payload.all_day.is_some() || payload.rrule.is_some();

    for (field, value) in updates {
        if let Some(value) = value {
            let sql = format!("UPDATE dcalendar_events SET {field} = ?, updated_at = ? WHERE id = ?");
            db::execute(&sql, &[value, now, &id_str]).map_err(|e| ApiError::internal("db_error", e))?;
        }
    }

    if timing_changed {
        let _ = db::execute("DELETE FROM dcalendar_event_exceptions WHERE event_id = ?", &[&id_str]);
    }

    if let Some(ref rems) = payload.reminders {
        db::execute("DELETE FROM dcalendar_reminders WHERE event_id = ?", &[&id_str]).map_err(|e| ApiError::internal("db_error", e))?;
        for r in rems {
            let off_str = r.to_string();
            db::execute("INSERT INTO dcalendar_reminders (event_id, offset_minutes) VALUES (?, ?)", &[&id_str, &off_str])
                .map_err(|e| ApiError::internal("db_error", e))?;
        }
    }

    Ok(Response::json(&json!({
        "event": {
            "id": event_id,
            "uuid": event.uuid
        }
    })))
}

/// PUT /events/:id
fn update_event(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let event_id: i64 = id_str.parse().map_err(|_| ApiError::not_found("not_found", "Invalid event ID"))?;

    let payload: UpdateEventPayload = req.json()?;
    let scope_in = payload.scope.as_deref().unwrap_or("all");
    if !matches!(scope_in, "this" | "following" | "all") {
        return Err(ApiError::unprocessable("invalid_scope", "Scope must be this, following, or all"));
    }
    let now = now_sec_iso();

    let event = get_event_by_id(event_id)?
        .ok_or_else(|| ApiError::not_found("not_found", "Event not found"))?;
    let (scope, orig_start_opt) = if event.rrule.is_none() {
        ("all", None)
    } else {
        (scope_in, payload.original_start.as_deref())
    };
    assert_occurrence(&event, scope, orig_start_opt)?;

    match scope {
        "this" => {
            if let Some(all_day) = payload.all_day
                && all_day != event.all_day
            {
                return Err(ApiError::unprocessable("all_day_scope", "Cannot change all_day on a single occurrence"));
            }
            let orig_start = orig_start_opt.unwrap_or("");
            let sql = r#"
                INSERT INTO dcalendar_event_exceptions (
                    event_id, original_start, cancelled, title, notes, location,
                    starts_at, ends_at, start_date, end_date, created_at, updated_at
                ) VALUES (?, ?, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(event_id, original_start) DO UPDATE SET
                    title = excluded.title, notes = excluded.notes, location = excluded.location,
                    starts_at = excluded.starts_at, ends_at = excluded.ends_at,
                    start_date = excluded.start_date, end_date = excluded.end_date,
                    updated_at = excluded.updated_at
            "#;
            let title = payload.title.as_deref().unwrap_or("");
            let notes = payload.notes.as_deref().unwrap_or("");
            let loc = payload.location.as_deref().unwrap_or("");
            let sa = payload.starts_at.as_deref().unwrap_or("");
            let ea = payload.ends_at.as_deref().unwrap_or("");
            let sd = payload.start_date.as_deref().unwrap_or("");
            let ed = payload.end_date.as_deref().unwrap_or("");

            db::execute(
                sql,
                &[
                    &id_str,
                    orig_start,
                    title,
                    notes,
                    loc,
                    sa,
                    ea,
                    sd,
                    ed,
                    &now,
                    &now,
                ],
            )
            .map_err(|e| ApiError::internal("db_error", e))?;

            Ok(Response::json(&json!({
                "event": {
                    "id": event_id,
                    "uuid": event.uuid
                }
            })))
        }
        "following" => {
            let orig_start = orig_start_opt.unwrap_or("");
            if is_first_occurrence(&event, orig_start) {
                return update_all_occurrences(event_id, &event, &payload, &now);
            }

            let old_rule = event.rrule.clone().unwrap_or_default();
            let before = count_occurrences_before(&event, orig_start);
            let old_count = Recurrence::parse_count(&old_rule);

            let mut next_rrule = payload.rrule.clone().unwrap_or_else(|| old_rule.clone());
            if let Some(oc) = old_count {
                let current_new_count = Recurrence::parse_count(&next_rrule);
                if current_new_count == Some(oc) {
                    let remaining = (oc - before).max(1);
                    next_rrule = Recurrence::with_count(&next_rrule, remaining);
                }
            }

            let title = payload.title.clone().unwrap_or_else(|| event.title.clone());
            if title.trim().is_empty() {
                return Err(ApiError::unprocessable("invalid_title", "Title cannot be empty"));
            }
            let notes = payload.notes.clone().or_else(|| event.notes.clone());
            let location = payload.location.clone().or_else(|| event.location.clone());
            let all_day = payload.all_day.unwrap_or(event.all_day);
            let all_day_str = if all_day { "1" } else { "0" };
            let tzid = payload.tzid.clone().unwrap_or_else(|| event.tzid.clone());
            let show_as = payload.show_as.clone().unwrap_or_else(|| event.show_as.clone());
            let visibility = payload.visibility.clone().unwrap_or_else(|| event.visibility.clone());
            let p_prov = event.project_provider.as_deref().unwrap_or("");
            let p_uid = event.project_uid.as_deref().unwrap_or("");
            let p_creator = event.project_creator.as_deref().unwrap_or("");

            let (starts_at, ends_at, start_date, end_date) = if all_day {
                let sd = payload.start_date.clone().unwrap_or_else(|| orig_start.to_string());
                let start_nd = NaiveDate::parse_from_str(&sd, "%Y-%m-%d")
                    .map_err(|_| ApiError::unprocessable("invalid_date", "Malformed start_date"))?;
                let days = event
                    .start_date
                    .as_deref()
                    .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                    .zip(event.end_date.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()))
                    .map(|(s, e)| (e - s).num_days().max(1))
                    .unwrap_or(1);
                let ed = payload
                    .end_date
                    .clone()
                    .unwrap_or_else(|| (start_nd + chrono::Duration::days(days)).format("%Y-%m-%d").to_string());
                NaiveDate::parse_from_str(&ed, "%Y-%m-%d")
                    .map_err(|_| ApiError::unprocessable("invalid_date", "Malformed end_date"))?;
                (String::new(), String::new(), sd, ed)
            } else {
                let sa = payload.starts_at.clone().unwrap_or_else(|| orig_start.to_string());
                let sa_dt = DateTime::parse_from_rfc3339(&sa)
                    .map_err(|_| ApiError::unprocessable("invalid_date", "Malformed starts_at"))?;
                let duration = event
                    .starts_at
                    .as_deref()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                    .zip(event.ends_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()))
                    .map(|(s, e)| e.signed_duration_since(s))
                    .unwrap_or_else(chrono::Duration::zero);
                let ea = payload
                    .ends_at
                    .clone()
                    .unwrap_or_else(|| (sa_dt + duration).to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                DateTime::parse_from_rfc3339(&ea)
                    .map_err(|_| ApiError::unprocessable("invalid_date", "Malformed ends_at"))?;
                (sa, ea, String::new(), String::new())
            };

            // Validate head truncation and tail rrule before modifying any rows.
            let truncated_head_rrule = prepare_truncated_rrule(&event, orig_start)?;
            if !next_rrule.is_empty() {
                let probe = EventItem {
                    all_day,
                    starts_at: (!all_day).then(|| starts_at.clone()),
                    ends_at: (!all_day).then(|| ends_at.clone()),
                    start_date: all_day.then(|| start_date.clone()),
                    end_date: all_day.then(|| end_date.clone()),
                    tzid: tzid.clone(),
                    rrule: Some(next_rrule.clone()),
                    ..event.clone()
                };
                if build_rrule_set(&probe, &next_rrule).is_none() {
                    return Err(ApiError::unprocessable("invalid_rrule", "Malformed recurrence rule"));
                }
            }

            // Insert the tail event first; if head truncation fails, roll back the tail insert.
            let new_uuid = Uuid::new_v4().to_string();
            let insert_sql = r#"
                INSERT INTO dcalendar_events (
                    uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date,
                    tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator,
                    created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#;
            db::execute(
                insert_sql,
                &[
                    &new_uuid,
                    &title,
                    notes.as_deref().unwrap_or(""),
                    location.as_deref().unwrap_or(""),
                    all_day_str,
                    &starts_at,
                    &ends_at,
                    &start_date,
                    &end_date,
                    &tzid,
                    &next_rrule,
                    &show_as,
                    &visibility,
                    p_prov,
                    p_uid,
                    p_creator,
                    &now,
                    &now,
                ],
            )
            .map_err(|e| ApiError::internal("db_error", e))?;

            let id_row = db::query("SELECT id FROM dcalendar_events WHERE uuid = ?", &[&new_uuid])
                .map_err(|e| ApiError::internal("db_error", e))?;
            let new_event_id: i64 = id_row
                .first()
                .and_then(|r| r.get("id"))
                .and_then(|s| s.parse().ok())
                .unwrap_or_default();
            let new_id_str = new_event_id.to_string();

            if let Err(err) = apply_truncation(event.id, truncated_head_rrule.as_deref(), orig_start, &now) {
                let _ = db::execute("DELETE FROM dcalendar_events WHERE id = ?", &[&new_id_str]);
                return Err(err);
            }

            let reminders = payload.reminders.clone().unwrap_or(event.reminders);
            for r in reminders {
                let off_str = r.to_string();
                let _ = db::execute(
                    "INSERT INTO dcalendar_reminders (event_id, offset_minutes) VALUES (?, ?)",
                    &[&new_id_str, &off_str],
                );
            }

            Ok(Response::json(&json!({
                "event": {
                    "id": new_event_id,
                    "uuid": new_uuid
                }
            })))
        }
        "all" => {
            update_all_occurrences(event_id, &event, &payload, &now)
        }
        _ => Err(ApiError::unprocessable("invalid_scope", "Scope must be this, following, or all")),
    }
}

/// DELETE /events/:id
fn destroy_event(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let event_id: i64 = id_str.parse().map_err(|_| ApiError::not_found("not_found", "Invalid event ID"))?;
    let query = req.query_params();
    let scope_in = query.get("scope").map(|s| s.as_str()).unwrap_or("all");
    if !matches!(scope_in, "this" | "following" | "all") {
        return Err(ApiError::unprocessable("invalid_scope", "Scope must be this, following, or all"));
    }

    let event = get_event_by_id(event_id)?
        .ok_or_else(|| ApiError::not_found("not_found", "Event not found"))?;
    let (scope, orig_start_opt) = if event.rrule.is_none() {
        ("all", None)
    } else {
        (scope_in, query.get("original_start").map(|s| s.as_str()))
    };
    assert_occurrence(&event, scope, orig_start_opt)?;

    if scope == "this" {
        let orig_start = orig_start_opt.unwrap_or("");
        let now = now_sec_iso();
        let sql = r#"
            INSERT INTO dcalendar_event_exceptions (
                event_id, original_start, cancelled, created_at, updated_at
            ) VALUES (?, ?, 1, ?, ?)
            ON CONFLICT(event_id, original_start) DO UPDATE SET cancelled = 1, updated_at = excluded.updated_at
        "#;
        let _ = db::execute(sql, &[&id_str, orig_start, &now, &now]);
    } else if scope == "following" {
        let orig_start = orig_start_opt.unwrap_or("");
        if is_first_occurrence(&event, orig_start) {
            let _ = db::execute("DELETE FROM dcalendar_reminders WHERE event_id = ?", &[&id_str]);
            let _ = db::execute("DELETE FROM dcalendar_event_exceptions WHERE event_id = ?", &[&id_str]);
            let _ = db::execute("DELETE FROM dcalendar_events WHERE id = ?", &[&id_str]);
        } else {
            let now = now_sec_iso();
            truncate_before(&event, orig_start, &now)?;
        }
    } else {
        let _ = db::execute("DELETE FROM dcalendar_reminders WHERE event_id = ?", &[&id_str]);
        let _ = db::execute("DELETE FROM dcalendar_event_exceptions WHERE event_id = ?", &[&id_str]);
        let _ = db::execute("DELETE FROM dcalendar_events WHERE id = ?", &[&id_str]);
    }

    Ok(Response::json(&json!({ "ok": true })))
}

/// GET /projects
fn list_projects(_req: Request) -> Result<Response, ApiError> {
    let core_projs = core::get_projects();
    let projects: Vec<Value> = core_projs
        .into_iter()
        .map(|p| {
            if let Ok(val) = serde_json::from_str::<Value>(&p.id) {
                if let Some(obj) = val.as_object() {
                    let provider = obj.get("provider").and_then(|v| v.as_str()).unwrap_or("core");
                    let uid = obj.get("uid").and_then(|v| v.as_str()).unwrap_or(&p.id);
                    let creator = obj.get("creator").and_then(|v| v.as_str()).unwrap_or("");
                    return json!({
                        "provider": provider,
                        "uid": uid,
                        "creator": creator,
                        "title": p.name,
                        "name": p.name,
                        "path": p.path
                    });
                }
            }
            json!({
                "provider": "core",
                "uid": p.id,
                "title": p.name,
                "name": p.name,
                "path": p.path
            })
        })
        .collect();

    Ok(Response::json(&json!({ "projects": projects })))
}

pub fn occurrence_key(occ: &Occurrence) -> String {
    if occ.all_day {
        occ.start_date.clone().unwrap_or_else(|| occ.start.clone())
    } else {
        occ.start.clone()
    }
}

pub fn start_of_occurrence(occ: &Occurrence) -> Option<DateTime<Utc>> {
    if occ.all_day {
        let date_str = occ.start_date.as_deref().unwrap_or(&occ.start);
        let nd = NaiveDate::parse_from_str(date_str, "%Y-%m-%d").ok()?;
        let tz: Tz = occ.tzid.parse().unwrap_or(Tz::UTC);
        let dt_local = tz.from_local_datetime(&nd.and_hms_opt(0, 0, 0)?).earliest()?;
        Some(dt_local.with_timezone(&Utc))
    } else {
        DateTime::parse_from_rfc3339(&occ.start).ok().map(|dt| dt.with_timezone(&Utc))
    }
}

fn scheduler_between(from: DateTime<Utc>, to: DateTime<Utc>) -> Result<Vec<Value>, ApiError> {
    let window_start = from - chrono::Duration::days(2);
    let window_end = to + chrono::Duration::days(28);

    let events_rows = db::query(
        "SELECT id, uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date, tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator, ics_uid, created_at, updated_at FROM dcalendar_events",
        &[],
    ).map_err(|e| ApiError::internal("db_error", e))?;

    let mut saved_map: HashMap<i64, DateTime<Utc>> = HashMap::new();
    let mut occurrences = Vec::new();

    for r in &events_rows {
        let ev = row_to_event(r);
        let id = ev.id;
        let created_at_s = r.get("created_at").unwrap_or_default();
        let updated_at_s = r.get("updated_at").unwrap_or_default();
        let created_dt = DateTime::parse_from_rfc3339(created_at_s).map(|d| d.with_timezone(&Utc)).ok();
        let updated_dt = DateTime::parse_from_rfc3339(updated_at_s).map(|d| d.with_timezone(&Utc)).ok();
        let saved_dt = match (created_dt, updated_dt) {
            (Some(c), Some(u)) => c.max(u),
            (Some(c), None) => c,
            (None, Some(u)) => u,
            (None, None) => Utc::now(),
        };
        saved_map.insert(id, saved_dt);

        expand_event(&ev, &window_start, &window_end, &mut occurrences);
    }

    let handled_rows = db::query(
        "SELECT event_id, occurrence_start, offset_minutes FROM dcalendar_reminder_deliveries",
        &[],
    ).unwrap_or_default();
    let mut handled: HashSet<String> = HashSet::new();
    for hr in handled_rows {
        if let (Some(ev_id), Some(occ_start), Some(off)) = (
            hr.get("event_id"),
            hr.get("occurrence_start"),
            hr.get("offset_minutes"),
        ) {
            handled.insert(format!("{ev_id}|{occ_start}|{off}"));
        }
    }

    let mut out: Vec<Value> = Vec::new();
    for occ in occurrences {
        if occ.reminders.is_empty() {
            continue;
        }
        let Some(start) = start_of_occurrence(&occ) else { continue };
        let occ_key = occurrence_key(&occ);
        let saved_dt = saved_map.get(&occ.id).copied().unwrap_or_else(Utc::now);

        for offset in &occ.reminders {
            let due = start - chrono::Duration::minutes(*offset);
            if due < from || due >= to {
                continue;
            }
            if due < saved_dt - chrono::Duration::seconds(60) {
                continue;
            }
            let handled_key = format!("{}|{}|{}", occ.id, occ_key, offset);
            if handled.contains(&handled_key) {
                continue;
            }
            out.push(json!({
                "event_id": occ.id,
                "occurrence_start": occ_key,
                "offset_minutes": offset,
                "due_at": due.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                "title": occ.title,
                "location": occ.location,
                "all_day": occ.all_day,
                "start": if !occ.all_day { Some(occ.start.clone()) } else { None },
                "start_date": if occ.all_day { occ.start_date.clone() } else { None },
                "tzid": occ.tzid,
                "show_as": occ.show_as,
            }));
        }
    }

    out.sort_by(|a, b| {
        let a_due = a.get("due_at").and_then(|v| v.as_str()).unwrap_or("");
        let b_due = b.get("due_at").and_then(|v| v.as_str()).unwrap_or("");
        a_due.cmp(b_due)
    });

    Ok(out)
}

/// GET /reminders/upcoming?horizon=
fn upcoming_reminders(req: Request) -> Result<Response, ApiError> {
    let query = req.query_params();
    let horizon: i64 = query
        .get("horizon")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1440);

    let now_dt = Utc::now();
    let from = now_dt - chrono::Duration::minutes(2);
    let to = now_dt + chrono::Duration::minutes(horizon);

    let reminders = scheduler_between(from, to)?;
    Ok(Response::json(&json!({
        "server_now": now_dt.format("%Y-%m-%dT%H:%M:%S.000Z").to_string(),
        "reminders": reminders
    })))
}

/// GET /reminders/missed
fn missed_reminders(_req: Request) -> Result<Response, ApiError> {
    let now_dt = Utc::now();
    let from = now_dt - chrono::Duration::hours(24);
    let to = now_dt - chrono::Duration::minutes(2);

    let reminders = scheduler_between(from, to)?;
    Ok(Response::json(&json!({ "reminders": reminders })))
}

#[derive(Debug, Deserialize)]
pub struct ClaimReminderPayload {
    pub event_id: i64,
    pub occurrence_start: String,
    pub offset_minutes: i64,
}

pub fn is_unique_violation(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("unique constraint") || lower.contains("constraint failed: unique") || err.contains("2067")
}

pub fn claim_insert_response(insert_result: Result<u64, String>, server_now: &str) -> Result<Response, ApiError> {
    match insert_result {
        Ok(_) => Ok(Response::json(&json!({
            "claimed": true,
            "reason": Value::Null,
            "server_now": server_now,
        }))),
        Err(err) if is_unique_violation(&err) => Ok(Response::json(&json!({
            "claimed": false,
            "reason": "taken",
            "server_now": server_now,
        }))),
        Err(err) => Err(ApiError::internal("db_error", err)),
    }
}

fn reminder_already_handled(ev_id_str: &str, occurrence_start: &str, off_str: &str) -> bool {
    !db::query(
        "SELECT id FROM dcalendar_reminder_deliveries WHERE event_id = ? AND occurrence_start = ? AND offset_minutes = ?",
        &[ev_id_str, occurrence_start, off_str],
    )
    .unwrap_or_default()
    .is_empty()
}

/// POST /reminders/claim
fn claim_reminder(req: Request) -> Result<Response, ApiError> {
    let payload: ClaimReminderPayload = req.json()?;
    let ev_id_str = payload.event_id.to_string();
    let off_str = payload.offset_minutes.to_string();
    let now_dt = Utc::now();
    let now_s = now_dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let server_now = now_dt.format("%Y-%m-%dT%H:%M:%S.000Z").to_string();

    if reminder_already_handled(&ev_id_str, &payload.occurrence_start, &off_str) {
        return Ok(Response::json(&json!({
            "claimed": false,
            "reason": "taken",
            "server_now": server_now,
        })));
    }

    let due_window = scheduler_between(now_dt - chrono::Duration::hours(24), now_dt + chrono::Duration::seconds(60))?;
    let found = due_window.iter().find(|r| {
        r.get("event_id").and_then(|v| v.as_i64()) == Some(payload.event_id)
            && r.get("occurrence_start").and_then(|v| v.as_str()) == Some(&payload.occurrence_start)
            && r.get("offset_minutes").and_then(|v| v.as_i64()) == Some(payload.offset_minutes)
    });

    if let Some(item) = found {
        let due_at = item.get("due_at").and_then(|v| v.as_str()).unwrap_or(&now_s);
        let sql = r#"
            INSERT INTO dcalendar_reminder_deliveries (
                event_id, occurrence_start, offset_minutes, due_at, delivered_at, created_at, updated_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?)
        "#;
        let res = db::execute(
            sql,
            &[
                &ev_id_str,
                &payload.occurrence_start,
                &off_str,
                due_at,
                &now_s,
                &now_s,
                &now_s,
            ],
        );
        return claim_insert_response(res, &server_now);
    }

    // Another concurrent claim may have committed while scheduler_between ran.
    if reminder_already_handled(&ev_id_str, &payload.occurrence_start, &off_str) {
        return Ok(Response::json(&json!({
            "claimed": false,
            "reason": "taken",
            "server_now": server_now,
        })));
    }

    let later_window = scheduler_between(now_dt + chrono::Duration::seconds(60), now_dt + chrono::Duration::days(1))?;
    let found_later = later_window.iter().any(|r| {
        r.get("event_id").and_then(|v| v.as_i64()) == Some(payload.event_id)
            && r.get("occurrence_start").and_then(|v| v.as_str()) == Some(&payload.occurrence_start)
            && r.get("offset_minutes").and_then(|v| v.as_i64()) == Some(payload.offset_minutes)
    });

    let reason = if found_later { "early" } else { "unknown" };
    Ok(Response::json(&json!({
        "claimed": false,
        "reason": reason,
        "server_now": server_now,
    })))
}

#[derive(Debug, Deserialize)]
pub struct DismissItem {
    pub event_id: i64,
    pub occurrence_start: String,
    pub offset_minutes: i64,
}

#[derive(Debug, Deserialize)]
pub struct DismissPayload {
    pub items: Vec<DismissItem>,
}

/// POST /reminders/dismiss
fn dismiss_reminders(req: Request) -> Result<Response, ApiError> {
    let payload: DismissPayload = req.json()?;
    let now_dt = Utc::now();
    let now_s = now_dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut count = 0;

    let missed_window = scheduler_between(now_dt - chrono::Duration::hours(24), now_dt - chrono::Duration::minutes(2))?;

    for item in payload.items {
        let match_item = missed_window.iter().find(|r| {
            r.get("event_id").and_then(|v| v.as_i64()) == Some(item.event_id)
                && r.get("occurrence_start").and_then(|v| v.as_str()) == Some(&item.occurrence_start)
                && r.get("offset_minutes").and_then(|v| v.as_i64()) == Some(item.offset_minutes)
        });

        if let Some(matched) = match_item {
            let due_at = matched.get("due_at").and_then(|v| v.as_str()).unwrap_or(&now_s);
            let ev_str = item.event_id.to_string();
            let off_str = item.offset_minutes.to_string();
            let sql = r#"
                INSERT INTO dcalendar_reminder_deliveries (
                    event_id, occurrence_start, offset_minutes, due_at, dismissed_at, created_at, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(event_id, occurrence_start, offset_minutes) DO UPDATE SET
                    dismissed_at = excluded.dismissed_at, updated_at = excluded.updated_at
            "#;
            if db::execute(
                sql,
                &[
                    &ev_str,
                    &item.occurrence_start,
                    &off_str,
                    due_at,
                    &now_s,
                    &now_s,
                    &now_s,
                ],
            ).is_ok() {
                count += 1;
            }
        }
    }

    Ok(Response::json(&json!({ "dismissed": count })))
}

fn is_shared_project(projects: &[core::ProjectInfo], provider: &str, uid: &str, creator: &str) -> bool {
    projects.iter().any(|p| {
        if let Ok(val) = serde_json::from_str::<Value>(&p.id) {
            val["provider"].as_str() == Some(provider)
                && val["uid"].as_str() == Some(uid)
                && val["creator"].as_str() == Some(creator)
        } else {
            p.id == uid
        }
    })
}

fn sweep_proposals() {
    let now = Utc::now();
    let rows = db::query(
        "SELECT id, sender, corr_id, created_at FROM dcalendar_proposals WHERE status = 'pending'",
        &[],
    )
    .unwrap_or_default();

    let now_str = now_sec_iso();
    for r in rows {
        let (Some(id), Some(sender), Some(corr_id), Some(created_at_str)) = (
            r.get("id"),
            r.get("sender"),
            r.get("corr_id"),
            r.get("created_at"),
        ) else {
            continue;
        };
        let Ok(dt) = DateTime::parse_from_rfc3339(created_at_str) else {
            continue;
        };
        let age_secs = (now - dt.with_timezone(&Utc)).num_seconds();
        if age_secs < 60 {
            // A proposal stored a moment ago may not have its inbound row settled yet.
            continue;
        }
        let expired = match availability::check_inbound_live(sender, corr_id) {
            Some(live) => !live,
            None => age_secs > 60 * 60 * 24 * 7,
        };
        if expired {
            let _ = db::execute(
                "UPDATE dcalendar_proposals SET status = 'expired', updated_at = ? WHERE id = ?",
                &[&now_str, id],
            );
        }
    }
}

/// GET /proposals
fn list_proposals(_req: Request) -> Result<Response, ApiError> {
    sweep_proposals();

    let core_projs = core::get_projects();
    let rows = db::query(
        "SELECT id, corr_id, sender, project_provider, project_uid, project_creator, title, duration_minutes, candidates, created_at FROM dcalendar_proposals WHERE status = 'pending' ORDER BY created_at",
        &[],
    )
    .unwrap_or_default();

    let mut proposals = Vec::new();
    for r in rows {
        let cands_str = r.get("candidates").unwrap_or("[]");
        let raw_cands: Value = serde_json::from_str(cands_str).unwrap_or(json!([]));
        let mut candidates_with_conflicts = Vec::new();

        if let Some(arr) = raw_cands.as_array() {
            for c in arr {
                let mut cand_obj = c.clone();
                let conflict = if let (Some(s_str), Some(e_str)) = (c.get("start").and_then(Value::as_str), c.get("end").and_then(Value::as_str)) {
                    if let (Ok(s), Ok(e)) = (DateTime::parse_from_rfc3339(s_str), DateTime::parse_from_rfc3339(e_str)) {
                        availability::has_clash(s.with_timezone(&Utc), e.with_timezone(&Utc))
                    } else {
                        false
                    }
                } else {
                    false
                };
                if let Some(map) = cand_obj.as_object_mut() {
                    map.insert("conflict".to_string(), json!(conflict));
                }
                candidates_with_conflicts.push(cand_obj);
            }
        }

        let p_prov = r.get("project_provider").unwrap_or("");
        let p_uid = r.get("project_uid").unwrap_or("");
        let p_creator = r.get("project_creator").unwrap_or("");
        let can_share = is_shared_project(&core_projs, p_prov, p_uid, p_creator);

        proposals.push(json!({
            "id": r.get("id").and_then(|s| s.parse::<i64>().ok()),
            "corr_id": r.get("corr_id"),
            "sender": r.get("sender"),
            "title": r.get("title"),
            "duration_minutes": r.get("duration_minutes").and_then(|s| s.parse::<i64>().ok()),
            "candidates": candidates_with_conflicts,
            "created_at": r.get("created_at"),
            "can_share": can_share,
            "project_ref": {
                "provider": p_prov,
                "uid": p_uid,
                "creator": p_creator,
            }
        }));
    }

    Ok(Response::json(&json!({ "proposals": proposals })))
}

#[derive(Debug, Deserialize)]
pub struct AcceptProposalPayload {
    pub index: usize,
    pub share: Option<bool>,
}

/// POST /proposals/:id/accept
fn accept_proposal(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let payload: AcceptProposalPayload = req.json()?;

    let claimed = db::execute(
        "UPDATE dcalendar_proposals SET status = 'accepting' WHERE id = ? AND status = 'pending'",
        &[&id_str],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    if claimed == 0 {
        return Err(ApiError::unprocessable("proposal", "The proposal is closed or already decided."));
    }

    let rows = db::query(
        "SELECT id, corr_id, sender, project_provider, project_uid, project_creator, title, duration_minutes, candidates FROM dcalendar_proposals WHERE id = ?",
        &[&id_str],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;
    let prop = match rows.first() {
        Some(p) => p,
        None => {
            let _ = db::execute("UPDATE dcalendar_proposals SET status = 'expired' WHERE id = ?", &[&id_str]);
            return Err(ApiError::not_found("not_found", "Proposal not found"));
        }
    };

    let corr_id = prop.get("corr_id").unwrap_or_default();
    let sender = prop.get("sender").unwrap_or_default();
    let title = prop.get("title").unwrap_or("Meeting");
    let cands_str = prop.get("candidates").unwrap_or("[]");
    let cands: Vec<Value> = serde_json::from_str(cands_str).unwrap_or_default();

    let candidate = match cands.get(payload.index) {
        Some(c) => c,
        None => {
            let _ = db::execute("UPDATE dcalendar_proposals SET status = 'pending' WHERE id = ?", &[&id_str]);
            return Err(ApiError::unprocessable("index", "The selected slot does not exist."));
        }
    };

    let proj_provider = prop.get("project_provider").unwrap_or("");
    let proj_uid = prop.get("project_uid").unwrap_or("");
    let proj_creator = prop.get("project_creator").unwrap_or("");
    let project_ref = json!({
        "provider": proj_provider,
        "uid": proj_uid,
        "creator": proj_creator,
    });

    match availability::check_project_member(sender, &project_ref) {
        Some(true) => {}
        Some(false) => {
            let now_str = now_sec_iso();
            let _ = db::execute(
                "UPDATE dcalendar_proposals SET status = 'rejected', updated_at = ? WHERE id = ?",
                &[&now_str, &id_str],
            );
            let _ = availability::complete_proposal_with_core(
                sender,
                corr_id,
                "rejected",
                "The proposer is no longer a project member.",
                Some("not_member"),
                None,
            );
            return Err(ApiError::unprocessable(
                "dcalendar::errors.proposal_sender_left",
                "The proposer is no longer a project member.",
            ));
        }
        None => {
            let _ = db::execute("UPDATE dcalendar_proposals SET status = 'pending' WHERE id = ?", &[&id_str]);
            return Err(ApiError::unprocessable(
                "dcalendar::errors.proposal_expired",
                "Could not verify project membership with core.",
            ));
        }
    }

    let start_str = candidate.get("start").and_then(Value::as_str).unwrap_or("");
    let end_str = candidate.get("end").and_then(Value::as_str).unwrap_or("");
    let start_dt = DateTime::parse_from_rfc3339(start_str)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let end_dt = DateTime::parse_from_rfc3339(end_str)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| start_dt + chrono::Duration::minutes(30));

    let should_share = payload.share.unwrap_or(false);
    let shared = should_share && is_shared_project(&core::get_projects(), proj_provider, proj_uid, proj_creator);
    let visibility = if shared { "shared" } else { "private" };

    let prefs = availability::preferences();
    let tzid = availability::owner_zone(&prefs).name().to_string();
    let timed_reminders: Vec<i64> = prefs["reminders"]["timed"]
        .as_array()
        .map(|arr| arr.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_else(|| vec![10]);

    let ev_uuid = Uuid::new_v4().to_string();
    let created_at = now_sec_iso();
    let sql = r#"
        INSERT INTO dcalendar_events (
            uuid, title, all_day, starts_at, ends_at, tzid, show_as, visibility,
            project_provider, project_uid, project_creator, created_at, updated_at
        ) VALUES (?, ?, 0, ?, ?, ?, 'busy', ?, ?, ?, ?, ?, ?)
    "#;

    if let Err(e) = db::execute(
        sql,
        &[
            &ev_uuid,
            title,
            &start_dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            &end_dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            &tzid,
            visibility,
            if shared { proj_provider } else { "" },
            if shared { proj_uid } else { "" },
            if shared { proj_creator } else { "" },
            &created_at,
            &created_at,
        ],
    ) {
        let _ = db::execute("UPDATE dcalendar_proposals SET status = 'expired' WHERE id = ?", &[&id_str]);
        return Err(ApiError::internal("db_error", e));
    }

    let ev_row = db::query("SELECT id FROM dcalendar_events WHERE uuid = ?", &[&ev_uuid])
        .unwrap_or_default();
    let ev_id: i64 = ev_row.first().and_then(|r| r.get("id")).and_then(|s| s.parse().ok()).unwrap_or_default();
    let ev_id_str = ev_id.to_string();

    for offset in timed_reminders {
        let off_str = offset.to_string();
        let _ = db::execute(
            "INSERT INTO dcalendar_reminders (event_id, offset_minutes) VALUES (?, ?)",
            &[&ev_id_str, &off_str],
        );
    }

    let summary = format!("Accepted: {} to {} (UTC).", start_str, end_str);
    let artifacts = json!({
        "start": start_str,
        "end": end_str,
    });

    let completed = availability::complete_proposal_with_core(
        sender,
        corr_id,
        "done",
        &summary,
        None,
        Some(artifacts),
    );

    if !completed {
        let _ = db::execute("DELETE FROM dcalendar_events WHERE id = ?", &[&ev_id_str]);
        let _ = db::execute("UPDATE dcalendar_proposals SET status = 'expired', updated_at = ? WHERE id = ?", &[&created_at, &id_str]);
        return Err(ApiError::unprocessable("dcalendar::errors.proposal_expired", "The proposal has expired."));
    }

    let _ = db::execute(
        "UPDATE dcalendar_proposals SET status = 'accepted', chosen_start = ?, event_id = ?, updated_at = ? WHERE id = ?",
        &[start_str, &ev_id_str, &created_at, &id_str],
    );

    Ok(Response::json(&json!({ "event": { "id": ev_id } })))
}

/// POST /proposals/:id/reject
fn reject_proposal(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();

    let claimed = db::execute(
        "UPDATE dcalendar_proposals SET status = 'rejecting' WHERE id = ? AND status = 'pending'",
        &[&id_str],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    if claimed == 0 {
        return Err(ApiError::unprocessable("proposal", "The proposal is closed or already decided."));
    }

    let rows = db::query("SELECT corr_id, sender FROM dcalendar_proposals WHERE id = ?", &[&id_str])
        .unwrap_or_default();
    let prop = match rows.first() {
        Some(p) => p,
        None => {
            let _ = db::execute("UPDATE dcalendar_proposals SET status = 'expired' WHERE id = ?", &[&id_str]);
            return Err(ApiError::not_found("not_found", "Proposal not found"));
        }
    };

    let corr_id = prop.get("corr_id").unwrap_or_default();
    let sender = prop.get("sender").unwrap_or_default();
    let now_str = now_sec_iso();

    let completed = availability::complete_proposal_with_core(
        sender,
        corr_id,
        "rejected",
        "Declined by the owner.",
        Some("owner_rejected"),
        None,
    );

    if !completed {
        let _ = db::execute(
            "UPDATE dcalendar_proposals SET status = 'expired', updated_at = ? WHERE id = ?",
            &[&now_str, &id_str],
        );
        return Err(ApiError::unprocessable(
            "dcalendar::errors.proposal_expired",
            "The proposal has expired.",
        ));
    }

    let _ = db::execute(
        "UPDATE dcalendar_proposals SET status = 'rejected', updated_at = ? WHERE id = ?",
        &[&now_str, &id_str],
    );

    Ok(Response::json(&json!({ "ok": true })))
}

fn default_preferences() -> Value {
    let workday = json!({ "start": "09:00", "end": "17:00" });
    json!({
        "timezone": Value::Null,
        "detected_timezone": Value::Null,
        "week_start": Value::Null,
        "reminders": {
            "timed": [10],
            "all_day": [-540]
        },
        "working_hours": {
            "0": Value::Null,
            "1": workday,
            "2": workday,
            "3": workday,
            "4": workday,
            "5": workday,
            "6": Value::Null
        },
        "hidden_sources": []
    })
}

/// GET /preferences
fn show_preferences(_req: Request) -> Result<Response, ApiError> {
    let prefs = kv::get_json::<Value>("dcalendar.preferences")
        .ok()
        .flatten()
        .unwrap_or_else(default_preferences);

    Ok(Response::json(&json!({ "preferences": prefs })))
}

/// PUT /preferences
fn update_preferences(req: Request) -> Result<Response, ApiError> {
    let patch: Value = req.json()?;
    let mut current = kv::get_json::<Value>("dcalendar.preferences")
        .ok()
        .flatten()
        .unwrap_or_else(default_preferences);

    if let (Some(cur_map), Some(patch_map)) = (current.as_object_mut(), patch.as_object()) {
        for (k, v) in patch_map {
            cur_map.insert(k.clone(), v.clone());
        }
    }

    let _ = kv::set_json("dcalendar.preferences", &current, None);
    Ok(Response::json(&json!({ "preferences": current })))
}

pub fn package() -> Package {
    let mut router = Router::new();

    router.get("/events", list_events);
    router.post("/events", create_event);
    router.put("/events/:id", update_event);
    router.delete("/events/:id", destroy_event);
    router.get("/projects", list_projects);
    router.get("/reminders/upcoming", upcoming_reminders);
    router.get("/reminders/missed", missed_reminders);
    router.post("/reminders/claim", claim_reminder);
    router.post("/reminders/dismiss", dismiss_reminders);
    router.get("/proposals", list_proposals);
    router.post("/proposals/:id/accept", accept_proposal);
    router.post("/proposals/:id/reject", reject_proposal);
    router.get("/preferences", show_preferences);
    router.put("/preferences", update_preferences);

    Package::new()
        .router(router)
        .extension("agent-mesh", "availability", |_input| Ok(current_block(Utc::now()).to_string()))
        .extension("agent-mesh", "dcalendar.availability", availability::handle)
        .extension("agent-mesh", "dcalendar.propose_slot", availability::handle_propose_slot)
}

/// The owner's current busy/focus block for core presence (`AvailabilitySource`): `{state, until}` or `null`.
/// Focus wins where both run; `until` is when that state stops.
pub fn current_block(now: DateTime<Utc>) -> Value {
    let zone = availability::owner_zone(&availability::preferences());
    let intervals: Vec<(i64, i64, bool)> = availability::occurrences(now - chrono::Duration::days(2), now + chrono::Duration::days(2))
        .iter()
        .filter(|o| o.show_as == "busy" || o.show_as == "focus")
        .filter_map(|o| {
            let (start, end) = availability::bounds(o, zone)?;
            Some((start, end, o.show_as == "focus"))
        })
        .collect();
    let state_at = |t: i64| {
        let running: Vec<&(i64, i64, bool)> = intervals.iter().filter(|(s, e, _)| *s <= t && t < *e).collect();
        if running.iter().any(|i| i.2) {
            Some("focus")
        } else if running.is_empty() {
            None
        } else {
            Some("busy")
        }
    };
    let t = now.timestamp();
    let Some(state) = state_at(t) else { return Value::Null };
    let mut boundaries: Vec<i64> = intervals.iter().flat_map(|(s, e, _)| [*s, *e]).filter(|b| *b > t).collect();
    boundaries.sort_unstable();
    boundaries.dedup();
    let until = boundaries
        .into_iter()
        .find(|b| state_at(*b) != Some(state))
        .and_then(|b| DateTime::from_timestamp(b, 0))
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S+00:00").to_string());
    json!({ "state": state, "until": until })
}

export_package!(package);
