-- DCalendar baseline migration
CREATE TABLE IF NOT EXISTS dcalendar_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    uuid TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    notes TEXT,
    location TEXT,
    all_day INTEGER NOT NULL DEFAULT 0,
    starts_at TEXT,
    ends_at TEXT,
    start_date TEXT,
    end_date TEXT,
    tzid TEXT NOT NULL,
    rrule TEXT,
    show_as TEXT NOT NULL DEFAULT 'busy',
    visibility TEXT NOT NULL DEFAULT 'private',
    project_provider TEXT,
    project_uid TEXT,
    project_creator TEXT,
    ics_uid TEXT,
    created_at TEXT,
    updated_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_dcalendar_events_starts_at ON dcalendar_events(starts_at);
CREATE INDEX IF NOT EXISTS idx_dcalendar_events_start_date ON dcalendar_events(start_date);
CREATE INDEX IF NOT EXISTS idx_dcalendar_events_ics_uid ON dcalendar_events(ics_uid);

CREATE TABLE IF NOT EXISTS dcalendar_event_exceptions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL REFERENCES dcalendar_events(id) ON DELETE CASCADE,
    original_start TEXT NOT NULL,
    cancelled INTEGER NOT NULL DEFAULT 0,
    title TEXT,
    notes TEXT,
    location TEXT,
    starts_at TEXT,
    ends_at TEXT,
    start_date TEXT,
    end_date TEXT,
    created_at TEXT,
    updated_at TEXT,
    UNIQUE(event_id, original_start)
);

CREATE TABLE IF NOT EXISTS dcalendar_reminders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL REFERENCES dcalendar_events(id) ON DELETE CASCADE,
    offset_minutes INTEGER NOT NULL,
    UNIQUE(event_id, offset_minutes)
);

CREATE TABLE IF NOT EXISTS dcalendar_reminder_deliveries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL REFERENCES dcalendar_events(id) ON DELETE CASCADE,
    occurrence_start TEXT NOT NULL,
    offset_minutes INTEGER NOT NULL,
    due_at TEXT NOT NULL,
    delivered_at TEXT,
    dismissed_at TEXT,
    created_at TEXT,
    updated_at TEXT,
    UNIQUE(event_id, occurrence_start, offset_minutes)
);

CREATE TABLE IF NOT EXISTS dcalendar_proposals (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    corr_id TEXT NOT NULL,
    sender TEXT NOT NULL,
    project_provider TEXT NOT NULL,
    project_uid TEXT NOT NULL,
    project_creator TEXT NOT NULL,
    title TEXT NOT NULL,
    duration_minutes INTEGER NOT NULL,
    candidates TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    chosen_start TEXT,
    event_id INTEGER REFERENCES dcalendar_events(id) ON DELETE SET NULL,
    created_at TEXT,
    updated_at TEXT,
    UNIQUE(sender, corr_id)
);

CREATE INDEX IF NOT EXISTS idx_dcalendar_proposals_status ON dcalendar_proposals(status);
