# DCalendar Today

Built-in rail widget (`"protected": true`, slug `dcalendar-today`) for the DCalendar plugin (`plugins/DCalendar/README.md`). It has no backend of its own and calls `/api/plugins/dcalendar`.

## What it does

- Shows today's date in the owner's display zone, the current or next event with a countdown, and today's list. A click opens the DCalendar window on that day.
- Hosts the reminder loop, because it is the only DCalendar surface that is always mounted. Every tab schedules the upcoming reminders; `POST /reminders/claim` lets exactly one tab show each one. The claimed reminder goes through `ctx.notify.send` (kind `reminder`, priority `high`, deduped by event/occurrence/offset), so the kernel host shows it as a toast or desktop notification, keeps it in the notification center, and lets it through do-not-disturb unless the user forbids that.
- Timers follow the server clock (`server_now` from `/reminders/upcoming` and `/reminders/claim`); a claim answered `early` is retried at the server's due time.
- On load and on every poll, reminders that fell due while the workspace was closed or asleep (last 24 hours) appear in a single dialog and are then dismissed.
- Shows the owner's status with the same switch as the window, and today's package items (deadlines) from core `ScheduleSources`.
- While the owner is in focus, reminders of other events are not claimed; they fire on the next poll after focus ends, or land in the missed list if that is more than two minutes later. A reminder of the focus event itself still fires.
- Reloads its list when the DCalendar window changes events (`dcalendar:changed` window event) and on the reminder loop's 60-second poll, so changes from another tab or the API arrive within a minute; the countdown ticks every 30 seconds.

## Known limit

Reminders only fire while this card is on the desktop: the card is the reminder host. Hiding or removing it (it is protected, so only from the layout) stops desktop reminders until it is back; a kernel-level host is the planned fix.
