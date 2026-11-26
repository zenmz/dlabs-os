#![allow(clippy::result_large_err, clippy::needless_borrow)]

pub mod availability;

use chrono::{DateTime, NaiveDate, Utc};
use dlabs_plugin_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::str::FromStr;
use uuid::Uuid;

const MAX_RANGE_DAYS: i64 = 400;
const WEEKDAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];

fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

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

fn expand_event(
    event: &EventItem,
    from_dt: &DateTime<Utc>,
    to_dt: &DateTime<Utc>,
    out: &mut Vec<Occurrence>,
) {
    let exceptions_sql = "SELECT original_start, cancelled, title, notes, location, starts_at, ends_at, start_date, end_date FROM dcalendar_event_exceptions WHERE event_id = ?";
    let id_str = event.id.to_string();
    let exceptions = db::query(exceptions_sql, &[&id_str]).unwrap_or_default();

    if let Some(ref rrule_str) = event.rrule {
        let start_str = if event.all_day { event.start_date.as_deref().unwrap_or("2026-01-01") } else { event.starts_at.as_deref().unwrap_or("2026-01-01T00:00:00Z") };
        let dt_start = if let Ok(dt) = DateTime::parse_from_rfc3339(start_str) { dt.with_timezone(&Utc) }
            else if let Ok(nd) = NaiveDate::parse_from_str(start_str, "%Y-%m-%d") { DateTime::from_naive_utc_and_offset(nd.and_hms_opt(0, 0, 0).unwrap_or_default(), Utc) }
            else { *from_dt };
        let full_rrule = format!("DTSTART:{}\nRRULE:{}", dt_start.format("%Y%m%dT%H%M%SZ"), rrule_str);
        let duration = if event.all_day {
            let days = event.start_date.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .zip(event.end_date.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()))
                .map(|(s, e)| (e - s).num_days()).unwrap_or(1);
            chrono::Duration::days(days)
        } else {
            event.starts_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .zip(event.ends_at.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()))
                .map(|(s, e)| e.signed_duration_since(s)).unwrap_or_else(chrono::Duration::zero)
        };
        if let Ok(rrule_set) = rrule::RRuleSet::from_str(&full_rrule) {
            for occ_time in rrule_set.into_iter().take(1000) {
                let occ_utc: DateTime<Utc> = occ_time.with_timezone(&Utc);
                if occ_utc + duration <= *from_dt || occ_utc >= *to_dt { continue; }
                let orig_start_key = if event.all_day { occ_utc.format("%Y-%m-%d").to_string() } else { occ_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true) };
                let mut is_cancelled = false;
                let mut title = event.title.clone();
                let mut notes = event.notes.clone();
                let mut location = event.location.clone();
                let mut occ_start = orig_start_key.clone();
                let mut occ_end = if event.all_day { (occ_utc + duration).format("%Y-%m-%d").to_string() } else { (occ_utc + duration).to_rfc3339_opts(chrono::SecondsFormat::Secs, true) };
                let mut is_exception = false;
                for ex in &exceptions {
                    if ex.get("original_start") == Some(&orig_start_key) {
                        is_exception = true;
                        if ex.get("cancelled").map(|s| s == "1" || s == "true").unwrap_or(false) { is_cancelled = true; break; }
                        if let Some(t) = ex.get("title").filter(|s| !s.is_empty()) { title = t.to_string(); }
                        if let Some(n) = ex.get("notes") { notes = Some(n.to_string()); }
                        if let Some(l) = ex.get("location") { location = Some(l.to_string()); }
                        if let Some(sa) = ex.get("starts_at").filter(|s| !s.is_empty()) { occ_start = sa.to_string(); }
                        if let Some(ea) = ex.get("ends_at").filter(|s| !s.is_empty()) { occ_end = ea.to_string(); }
                    }
                }
                if !is_cancelled { out.push(Occurrence {
                    id: event.id, uuid: event.uuid.clone(), title, notes, location, all_day: event.all_day,
                    start: occ_start, end: occ_end, start_date: event.start_date.clone(), end_date: event.end_date.clone(),
                    tzid: event.tzid.clone(), rrule: event.rrule.clone(), show_as: event.show_as.clone(), visibility: event.visibility.clone(),
                    is_exception, original_start: Some(orig_start_key), reminders: event.reminders.clone(),
                }); }
            }
        }
    } else {
        // Single event
        let start_str = if event.all_day { event.start_date.clone().unwrap_or_default() } else { event.starts_at.clone().unwrap_or_default() };
        let end_str = if event.all_day { event.end_date.clone().unwrap_or_default() } else { event.ends_at.clone().unwrap_or_default() };
        out.push(Occurrence {
            id: event.id, uuid: event.uuid.clone(), title: event.title.clone(), notes: event.notes.clone(), location: event.location.clone(),
            all_day: event.all_day, start: start_str, end: end_str, start_date: event.start_date.clone(), end_date: event.end_date.clone(),
            tzid: event.tzid.clone(), rrule: None, show_as: event.show_as.clone(), visibility: event.visibility.clone(),
            is_exception: false, original_start: None, reminders: event.reminders.clone(),
        });
    }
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

/// PUT /events/:id
fn update_event(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let event_id: i64 = id_str.parse().map_err(|_| ApiError::not_found("not_found", "Invalid event ID"))?;

    let payload: UpdateEventPayload = req.json()?;
    let scope = payload.scope.as_deref().unwrap_or("all");
    if !matches!(scope, "this" | "following" | "all") {
        return Err(ApiError::unprocessable("invalid_scope", "Scope must be this, following, or all"));
    }
    if scope == "following" {
        return Err(ApiError::unprocessable("unsupported_scope", "Following-scope updates are not supported"));
    }
    if scope == "this" && payload.original_start.as_deref().unwrap_or("").is_empty() {
        return Err(ApiError::unprocessable("invalid_occurrence", "original_start is required for this-scope update"));
    }
    let now = now_sec_iso();

    // Verify event exists
    let existing = db::query("SELECT uuid FROM dcalendar_events WHERE id = ?", &[&id_str])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let event_uuid = existing
        .first()
        .and_then(|r| r.get("uuid"))
        .ok_or_else(|| ApiError::not_found("not_found", "Event not found"))?
        .to_string();

    match scope {
        "this" => {
            let orig_start = payload.original_start.as_deref().unwrap_or("");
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
        }
        "following" => return Err(ApiError::unprocessable("unsupported_scope", "Following-scope updates are not supported")),
        "all" => {
            let all_day = payload.all_day.map(|v| if v { "1" } else { "0" });
            let updates = [
                ("title", payload.title.as_deref()), ("notes", payload.notes.as_deref()),
                ("location", payload.location.as_deref()), ("all_day", all_day),
                ("starts_at", payload.starts_at.as_deref()), ("ends_at", payload.ends_at.as_deref()),
                ("start_date", payload.start_date.as_deref()), ("end_date", payload.end_date.as_deref()),
                ("tzid", payload.tzid.as_deref()), ("rrule", payload.rrule.as_deref()),
                ("show_as", payload.show_as.as_deref()), ("visibility", payload.visibility.as_deref()),
            ];
            for (field, value) in updates {
                if let Some(value) = value {
                    let sql = format!("UPDATE dcalendar_events SET {field} = ?, updated_at = ? WHERE id = ?");
                    db::execute(&sql, &[value, &now, &id_str]).map_err(|e| ApiError::internal("db_error", e))?;
                }
            }
            if let Some(rems) = payload.reminders {
                db::execute("DELETE FROM dcalendar_reminders WHERE event_id = ?", &[&id_str]).map_err(|e| ApiError::internal("db_error", e))?;
                for r in rems {
                    let off_str = r.to_string();
                    db::execute("INSERT INTO dcalendar_reminders (event_id, offset_minutes) VALUES (?, ?)", &[&id_str, &off_str])
                        .map_err(|e| ApiError::internal("db_error", e))?;
                }
            }
        }
        _ => return Err(ApiError::unprocessable("invalid_scope", "Scope must be this, following, or all")),
    }

    Ok(Response::json(&json!({
        "event": {
            "id": event_id,
            "uuid": event_uuid
        }
    })))
}

/// DELETE /events/:id
fn destroy_event(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let query = req.query_params();
    let scope = query.get("scope").map(|s| s.as_str()).unwrap_or("all");

    if scope == "this" {
        let orig_start = query.get("original_start").map(|s| s.as_str()).unwrap_or("");
        let now = now_sec_iso();
        let sql = r#"
            INSERT INTO dcalendar_event_exceptions (
                event_id, original_start, cancelled, created_at, updated_at
            ) VALUES (?, ?, 1, ?, ?)
            ON CONFLICT(event_id, original_start) DO UPDATE SET cancelled = 1, updated_at = excluded.updated_at
        "#;
        let _ = db::execute(sql, &[&id_str, orig_start, &now, &now]);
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
            json!({
                "provider": "core",
                "uid": p.id,
                "name": p.name,
                "path": p.path
            })
        })
        .collect();

    Ok(Response::json(&json!({ "projects": projects })))
}

/// GET /reminders/upcoming?horizon=
fn upcoming_reminders(req: Request) -> Result<Response, ApiError> {
    let query = req.query_params();
    let horizon: i64 = query
        .get("horizon")
        .and_then(|s| s.parse().ok())
        .unwrap_or(1440);

    let now_dt = Utc::now();
    let limit_dt = now_dt + chrono::Duration::minutes(horizon);

    let from = now_dt - chrono::Duration::days(2);
    let to = limit_dt + chrono::Duration::days(28);
    let rows = db::query("SELECT id, uuid, title, notes, location, all_day, starts_at, ends_at, start_date, end_date, tzid, rrule, show_as, visibility, project_provider, project_uid, project_creator, ics_uid FROM dcalendar_events", &[])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let mut occurrences = Vec::new();
    for row in rows { expand_event(&row_to_event(&row), &from, &to, &mut occurrences); }
    let mut reminders = Vec::new();
    for occurrence in occurrences {
        let start = if occurrence.all_day {
            occurrence.start_date.as_deref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .map(|d| DateTime::from_naive_utc_and_offset(d.and_hms_opt(0, 0, 0).unwrap_or_default(), Utc))
        } else { DateTime::parse_from_rfc3339(&occurrence.start).ok().map(|d| d.with_timezone(&Utc)) };
        let Some(start) = start else { continue };
        for offset in &occurrence.reminders {
            let due = start - chrono::Duration::minutes(*offset);
            if due >= now_dt && due <= limit_dt {
                reminders.push(json!({"event_id": occurrence.id, "occurrence_start": occurrence.original_start.clone().unwrap_or_else(|| occurrence.start.clone()), "offset_minutes": offset, "due_at": due.to_rfc3339()}));
            }
        }
    }
    reminders.sort_by(|a, b| a["due_at"].as_str().cmp(&b["due_at"].as_str()));
    Ok(Response::json(&json!({ "server_now": now_iso(), "reminders": reminders })))
}

/// GET /reminders/missed
fn missed_reminders(_req: Request) -> Result<Response, ApiError> {
    let now_dt = Utc::now();
    let rows = db::query(
        "SELECT event_id, occurrence_start, offset_minutes, due_at FROM dcalendar_reminder_deliveries WHERE due_at < ? AND dismissed_at IS NULL AND delivered_at IS NULL ORDER BY due_at",
        &[&now_dt.to_rfc3339()],
    )
    .unwrap_or_default();

    let mut reminders = Vec::new();
    for r in rows {
        reminders.push(json!({
            "event_id": r.get("event_id").and_then(|s| s.parse::<i64>().ok()),
            "occurrence_start": r.get("occurrence_start"),
            "offset_minutes": r.get("offset_minutes").and_then(|s| s.parse::<i64>().ok()),
            "due_at": r.get("due_at"),
        }));
    }

    Ok(Response::json(&json!({ "reminders": reminders })))
}

#[derive(Debug, Deserialize)]
pub struct ClaimReminderPayload {
    pub event_id: i64,
    pub occurrence_start: String,
    pub offset_minutes: i64,
}

/// POST /reminders/claim
fn claim_reminder(req: Request) -> Result<Response, ApiError> {
    let payload: ClaimReminderPayload = req.json()?;
    let ev_id_str = payload.event_id.to_string();
    let off_str = payload.offset_minutes.to_string();
    let now = now_iso();

    let sql = r#"
        INSERT INTO dcalendar_reminder_deliveries (
            event_id, occurrence_start, offset_minutes, due_at, delivered_at, created_at, updated_at
        ) VALUES (?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(event_id, occurrence_start, offset_minutes) DO UPDATE SET
            delivered_at = excluded.delivered_at, updated_at = excluded.updated_at
    "#;
    let _ = db::execute(
        sql,
        &[
            &ev_id_str,
            &payload.occurrence_start,
            &off_str,
            &now,
            &now,
            &now,
            &now,
        ],
    );

    Ok(Response::json(&json!({
        "event_id": payload.event_id,
        "occurrence_start": payload.occurrence_start,
        "offset_minutes": payload.offset_minutes,
        "delivered_at": now,
        "server_now": now,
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
    let now = now_iso();
    let mut count = 0;

    for item in payload.items {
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
                &now,
                &now,
                &now,
                &now,
            ],
        )
        .is_ok()
        {
            count += 1;
        }
    }

    Ok(Response::json(&json!({ "dismissed": count })))
}

/// GET /proposals
fn list_proposals(_req: Request) -> Result<Response, ApiError> {
    let rows = db::query(
        "SELECT id, corr_id, sender, project_provider, project_uid, project_creator, title, duration_minutes, candidates, created_at FROM dcalendar_proposals WHERE status = 'pending' ORDER BY created_at",
        &[],
    )
    .unwrap_or_default();

    let mut proposals = Vec::new();
    for r in rows {
        let cands_str = r.get("candidates").unwrap_or("[]");
        let candidates: Value = serde_json::from_str(cands_str).unwrap_or(json!([]));

        proposals.push(json!({
            "id": r.get("id").and_then(|s| s.parse::<i64>().ok()),
            "corr_id": r.get("corr_id"),
            "sender": r.get("sender"),
            "title": r.get("title"),
            "duration_minutes": r.get("duration_minutes").and_then(|s| s.parse::<i64>().ok()),
            "candidates": candidates,
            "created_at": r.get("created_at"),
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

    let rows = db::query("SELECT id, title, duration_minutes, candidates FROM dcalendar_proposals WHERE id = ?", &[&id_str])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let prop = rows.first().ok_or_else(|| ApiError::not_found("not_found", "Proposal not found"))?;

    let title = prop.get("title").unwrap_or("Meeting");
    let duration: i64 = prop.get("duration_minutes").and_then(|s| s.parse().ok()).unwrap_or(30);
    let cands_str = prop.get("candidates").unwrap_or("[]");
    let cands: Vec<String> = serde_json::from_str(cands_str).unwrap_or_default();

    let chosen_start = cands.get(payload.index).cloned().unwrap_or_else(now_sec_iso);
    let start_dt = DateTime::parse_from_rfc3339(&chosen_start)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());
    let end_dt = start_dt + chrono::Duration::minutes(duration);

    // Create event
    let ev_uuid = Uuid::new_v4().to_string();
    let created_at = now_sec_iso();
    let sql = r#"
        INSERT INTO dcalendar_events (
            uuid, title, all_day, starts_at, ends_at, tzid, show_as, visibility, created_at, updated_at
        ) VALUES (?, ?, 0, ?, ?, 'UTC', 'busy', 'private', ?, ?)
    "#;
    db::execute(
        sql,
        &[
            &ev_uuid,
            title,
            &start_dt.to_rfc3339(),
            &end_dt.to_rfc3339(),
            &created_at,
            &created_at,
        ],
    )
    .map_err(|e| ApiError::internal("db_error", e))?;

    let ev_row = db::query("SELECT id FROM dcalendar_events WHERE uuid = ?", &[&ev_uuid])
        .map_err(|e| ApiError::internal("db_error", e))?;
    let ev_id: i64 = ev_row.first().and_then(|r| r.get("id")).and_then(|s| s.parse().ok()).unwrap_or_default();
    let ev_id_str = ev_id.to_string();

    let _ = db::execute(
        "UPDATE dcalendar_proposals SET status = 'accepted', chosen_start = ?, event_id = ? WHERE id = ?",
        &[&chosen_start, &ev_id_str, &id_str],
    );

    Ok(Response::json(&json!({ "event": { "id": ev_id } })))
}

/// POST /proposals/:id/reject
fn reject_proposal(req: Request) -> Result<Response, ApiError> {
    let id_str = req.path_params.get("id").cloned().unwrap_or_default();
    let _ = db::execute("UPDATE dcalendar_proposals SET status = 'rejected' WHERE id = ?", &[&id_str]);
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
