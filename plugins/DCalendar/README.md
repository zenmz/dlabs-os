# DCalendar

Built-in personal calendar (`"protected": true`): every node has it and it cannot be uninstalled. Requirements: SRS `dcalendar` in DSpec (`plugins/DSpec/docs/srs/dcalendar/`); cross-node contract: `docs/10-planning/40-agent-mesh.md` §3.7–3.9.

## What it does

- Personal events: timed or all-day, recurring (RRULE subset), edit/delete with scope *this*, *this and following*, *all*.
- Day and week views on `Scheduler`, month view on `Calendar` (`@dlabsos/ui`); drag to move, resize, or create.
- Working hours, display zone, week start, and default reminders as preferences with working defaults.
- Visibility per event: `private` (default) or `shared` to one project; sharing stays refused until core exposes project membership.
- Owner status switch (online, busy, focus, away, with an expiry: until the running event ends, 30 min, 1 h, until work ends, or until changed). Core stores the status (`PUT /api/agent-mesh/presence`); the switch is hidden while that API is absent.
- Binds core `AvailabilitySource`: `currentBlock()` returns the busy/focus block running now (focus wins where both run, `until` is when that state stops). Titles never leave it.
- Shows read-only items that installed packages publish through core `ScheduleSources` (`/api/agent-mesh/schedule/sources`), each fetched on its own; a failing source is marked unavailable, a slow one is drawn when it arrives. The owner can hide a source (`hidden_sources`). A click opens the owning package (`open_intent.plugin`, else the source id's package).
- Agent card `dcalendar` (registered when core resolves `AgentRegistry`, i.e. where the agent mesh runs):
  - `dcalendar.availability` (read, `model: false`, focus-exempt via `PolicyGates`): `data` = `{range, presence, blocks[{start, end, kind: busy|focus|outside_hours}], shared[{start, end, title}]}` plus a one-line `text`. The range is clipped to now..31 days; blocks are merged with focus over busy over outside_hours; only the owner's own events count (schedule-source items never do); titles appear only for events shared to the asking project; a manual focus adds a focus block until its expiry (or the end of the working day). Core policy answers non-members, private projects, and rate limits before the handler runs.
  - `dcalendar.propose_slot` (action, `model: false`): after core approval the handler stores the proposal and returns `pending`; the owner picks a slot (clashes marked) or declines in the window, which completes the action through `ApprovalQueue::complete` with only the chosen slot (or `owner_rejected`). A proposal that core already timed out closes as expired and creates nothing.
- Working hours for free/busy use the display zone, or the browser zone the window last reported (`detected_timezone`).
- New all-day events default to `free`, so markers such as trips or birthdays do not block the day unless the owner chooses busy.

## Storage and time

SQLite tables `dcalendar_events`, `dcalendar_event_exceptions`, `dcalendar_reminders`; preferences in `Setting` `dcalendar.preferences`. Nothing leaves the node.

- Timed events: UTC instants plus the IANA zone they were created in (`tzid`). Recurrence expands in that zone (`rlanvin/php-rrule`), so 09:00 stays 09:00 across DST.
- All-day events: dates without a zone, `end_date` exclusive (the API takes an inclusive end).
- An exception row is keyed by the occurrence's original start (`Y-m-d\TH:i:s\Z`, or `Y-m-d` for all-day). Changing a series' timing or rule drops its exceptions, because their keys no longer match.
- *All* applied to a dragged occurrence shifts the whole series by the same delta. *This and following* ends the old rule with `UNTIL` (dropping `COUNT`) and starts a new event.

## API (`/api/plugins/dcalendar`, `browser.origin`)

| Route | Purpose |
|---|---|
| `GET /events?from&to` | occurrences overlapping the range (max 400 days) |
| `POST /events` | create; `start`/`end` as `Y-m-d\TH:i` in `tzid`, or `start_date`/`end_date` when `all_day` |
| `PUT /events/{id}` | full payload plus `scope` and `original_start` |
| `DELETE /events/{id}` | `scope` and `original_start` |
| `GET /projects` | projects an event may be shared to |
| `GET`/`PUT /preferences` | preferences (partial update) |

## Tests

```bash
php artisan test plugins/DCalendar/Tests
node --test plugins/DCalendar/frontend/lib/__tests__/*.test.js
```
