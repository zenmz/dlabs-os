# DCalendar Today

Built-in rail widget (`"protected": true`, slug `dcalendar-today`) for the DCalendar plugin (`plugins/DCalendar/README.md`). It has no backend of its own and calls `/api/plugins/dcalendar`.

## What it does

- Shows today's date in the owner's display zone, the current or next event with a countdown, and today's list. A click opens the DCalendar window on that day.
- Hosts the reminder loop, because it is the only DCalendar surface that is always mounted. Every tab schedules the upcoming reminders; `POST /reminders/claim` lets exactly one tab show each one. With notification permission it uses a desktop notification, otherwise a sticky core toast.
- On load, reminders that fell due while the workspace was closed (last 24 hours) appear once in a single dialog and are then dismissed.
- Reloads when the DCalendar window changes events (`dcalendar:changed` window event) and every 30 seconds for the countdown.
