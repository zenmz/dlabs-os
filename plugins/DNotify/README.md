# Plugin: DNotify (`dnotify`)

Built-in (`"protected": true`) notification center. No backend: it uses only `ctx.notify.center` and `/api/sdk/v1` with the `notifications.manage` permission. Platform contract: [`45-notifications.md`](../../docs/00-reference/50-workspace/45-notifications.md).

## Layout

| Path | Role |
|---|---|
| `frontend/App.svelte` | Sidebar: Inbox / Settings; `ctx.args.view === 'settings'` opens Settings |
| `frontend/components/Inbox.svelte` | History grouped by day, All/Unread and source filters, mark all read, clear; a click opens the notification's intent and marks it read |
| `frontend/components/Settings.svelte` | Global toast/desktop/sound switches, browser permission, test notification, do-not-disturb (manual or daily window, urgent pass-through), per-app on/desktop/sound |

## Known limit

Keyed notifications of other packages (`title_key`) show the raw key here; the kernel host renders them in toasts and OS notifications.
