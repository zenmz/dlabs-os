# Notifications

Core notification service: a package sends, the kernel host decides how to show it, the user steers it in the notification center (`plugins/DNotify`, `widgets/NotifyBell`). Read this before a package notifies the user; the API is part of the [package SDK](05-sdk.md).

## Sending

| Side | Call |
|---|---|
| Frontend | `ctx.notify.send({ kind, title, body?, title_key?, body_key?, params?, level?, priority?, dedupe_key?, group_key?, icon?, intent?, meta?, present?, transient? })` |
| Core (Rust) | `dlabs_http::sdk::notify::send(&state, &pool, source, &data)` (never fails), `send_or_fail`, `resolve`, `resolve_group`, `forget` |
| HTTP | `POST /api/sdk/v1/notifications`; the source is the `X-DLabsOS-Package` caller (or `kernel`), never a body field |

- `kind` `^[a-z0-9][a-z0-9._-]*$`; `title` ≤ 200 or `title_key` (`ns::key`, rendered by the host with `params`); `body` ≤ 1000.
- `level` `info|success|warning|error`; `priority` `low|normal|high` (high stays on screen and may pass DND).
- `dedupe_key` is unique per source: a second send with the same key stores nothing and answers 200 `created: false`.
- `intent` `{slug, args}` is opened on click through `openIntent`.
- `meta.present` (`auto|sound|silent`) is a per-send presentation hint; `meta.duration_ms` sets the banner lifetime. `meta`, `params` and `intent.args` are capped at 4 KB JSON each.
- `resolve` marks one notification read by `dedupe_key`, or a whole `group_key`, only among the caller's own rows.
- Over HTTP a storage failure answers 503 `sdk.notification_unavailable`; invalid input answers 422.

## Storage

Core table `sdk_notifications` (migration `0003_sdk_notifications`; lowercase ULID `id`, strictly increasing within the process, doubles as the feed cursor). Each insert prunes read rows older than 30 days and keeps at most 2000 rows (`notify::KEEP_READ_DAYS`, `MAX_ROWS`); there is no scheduler.

Each stored notification is announced with the **id only**: `notification.created` on the event bus, and on the public realtime channel `notifications` through the Pusher HTTP API at `127.0.0.1:{ports.realtime}` when realtime keys are configured. Content is fetched from the feed, so it never travels the public channel. A broadcast failure is swallowed.

## Kernel host

`resources/js/kernel/notify/host.js` pulls `GET /api/sdk/v1/notifications/feed?after={cursor}` on the Echo event, on a cross-tab nudge, every 20 s without Echo (60 s with), and when the tab becomes visible. The feed also re-sends the last 30 s, because ids are minted before the insert and may land behind the cursor; the host drops ids it has seen. The first pull (no cursor) returns the newest 50 undelivered, unread rows of the last day. One tab presents (Web Lock `dlabsos-notify-presenter`) and marks pulled rows `delivered`.

## Preferences

Setting `notifications.prefs` (merged over the defaults and validated; unknown keys dropped, `{}` changes nothing): `toast`, `os`, `sound`, `dnd { manual, until, schedule { enabled, from, to }, allow_high }`, `packages { slug: { enabled, toast, os, sound, kinds { kind: bool } } }`. `from`/`to` are `HH:MM`.

## API for the notification center

Needs `notifications.manage` (or no package header, i.e. the kernel): `GET notifications?source=&unread=&before=&limit=`, `GET notifications/feed?after=`, `GET notifications/unread-count`, `POST notifications/read|delete {ids | all: true, source?}` (answer `{count}` unread), `POST notifications/delivered {ids}`, `GET`/`PUT notifications/prefs`. In JS: `ctx.notify.center`.

## Boot hooks

A package that must listen while its window is closed sets manifest `"boot": true` (SDK packages also need `"background"`) and ships `frontend/boot.js` exporting `boot(ctx) → dispose?`, run once per tab by `kernel/sdk/bootLoader.js` with `ctx.identity.kind === 'boot'`.
