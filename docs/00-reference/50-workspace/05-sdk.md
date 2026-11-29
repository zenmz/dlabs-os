# Package SDK

The SDK is the public, versioned API between core and packages: anything a plugin or widget uses from core goes through it, everything else is internal. Read this before writing a package frontend or reaching for a kernel module. Mount contracts: [plugins](10-plugins.md), [widgets](20-widgets.md).

## Layers

| Layer | Public surface |
|---|---|
| JS | the `ctx` handed to `mount`/`mountSurface`, typed by `@dlabsos/sdk`; plus `@dlabsos/ui` and `@dlabsos/i18n` |
| HTTP | `/api/sdk/v1/*` ([HTTP](#http-apisdkv1)) and the package's own `apiBase` |
| Rust | `dlabs_plugin_host::sdk` (version, capability vocabulary, grants) and `dlabs_http::sdk` (caller identification, notifications) |

Internal: `@dlabsos/kernel/*`, `@dlabsos/shared/*`, relative imports into `resources/js/kernel`, and core routes other than `/api/sdk/v1`.

## Versioning

- `dlabs_plugin_host::sdk::SDK_VERSION` (`1.2.0`) and `SDK_VERSION` in `resources/js/kernel/sdk/capabilities.js` carry the same value; `crates/dlabs-plugin-host/tests/sdk_test.rs` keeps them, and the capability lists, equal. The kernel contract version is `CURRENT_KERNEL_VERSION` (`1.9.0`: 1.8.0 added the SDK, 1.9.0 notifications, boot hooks and `ctx.windows`).
- A package opts in with manifest `"sdk": "^1.0"` (`sdk::satisfies` reads `^`, `~`, `>=` and an exact version; a bare `1` means `1.0.0`) and lists its capabilities in `"permissions"` as a list of strings. It also declares `compat.min_kernel` `"1.8.0"`, because older kernels only read `compat`.
- In Rust manifests an **object** `"permissions"` is the native host permission map of the WASM backend (`db`, `files`, `process`, `secrets`, `keyvault`, `licensing`, `manage_packages`, `p2p` frame/blob calls, `packages`, … — see `wit/dlabsos-plugin/`); only a **list** holds JS SDK capabilities. An SDK package with a WASM backend therefore cannot mix list-form SDK capabilities into its host permission map.
- **Legacy mode:** a manifest without `"sdk"` gets the full ctx with every capability. Legacy mode ends with SDK 2.0.
- Additive changes bump the minor version. A removal is deprecated for at least one minor first and lands no earlier than the next major. `/api/sdk/v1` stays frozen once released; a breaking HTTP change opens `/api/sdk/v2` next to it.

## Install-time check

`PackageInstaller::inspect` (and so `install`) refuses, before extracting anything, a package whose `"sdk"` range this host does not meet or whose `"permissions"` list holds an unknown name (`PackageError::SdkIncompatible`, message from `sdk.incompatible` / `sdk.unknown_permission`). The returned `PermissionDiff` lists every SDK capability as category `sdk` (title = label from the `sdk.capability.*` catalog keys, detail = capability); a capability is new unless the installed version already granted it, and an installed legacy package already had them all. New capabilities need consent like new host permissions.

`dlabs-server package install` prints the review: a legacy package is announced as running with full access; an SDK package lists `- {capability}: {label}`, marking `[new]` on an upgrade. It refuses an installed slug without `--force`, and when consent is needed it asks `Install it? [Y/n]` on a terminal; without one it needs `--consent`.

## `@dlabsos/sdk`

`resources/js/sdk/` (Vite alias `@dlabsos/sdk`; in the browser import map, and external in `resources/js/package-build`):

| Import | Contents |
|---|---|
| `@dlabsos/sdk` | `SDK_VERSION`, `CAPABILITIES`, `SdkCapabilityError`, `ApiError`, `SDK_HTTP_BASE`, `hasCapability(ctx, cap)`, JSDoc `Ctx` typedef |
| `@dlabsos/sdk/utils/{name}.js` | pure helpers re-exported from the kernel |

## Capabilities

`resources/js/kernel/sdk/capabilities.js` and `dlabs_plugin_host::sdk::CAPABILITIES` hold the vocabulary: `p2p.docs`, `p2p.files`, `p2p.signal`, `p2p.events`, `p2p.contacts`, `p2p.contacts.write`, `p2p.admin`, `windows.observe`, `cards.read`, `appearance.write`, `keyvault.sign`, `notifications.manage`, `notifications.send`, `background`, plus labelled `p2p.mailbox:{label}` and `p2p.feed:{label}`. `sdk::granted(manifest)` returns the `Grants`, dropping unknown names.

Core does not sandbox package frontends: they share the JS realm and the origin. Capabilities keep honest packages on the contract and make their reach visible; they do not contain hostile code.

## HTTP: `/api/sdk/v1`

`dlabs_http::sdk::router`, nested in `router.rs` under the global origin guard. `ctx.api.sdk(path)` calls it with the package header.

| Endpoint | Capability | Answer |
|---|---|---|
| `GET identity` | baseline | `sdk_version`, `kernel_version`, `locale`, `caller {slug, legacy, capabilities}` |
| `GET`/`PUT`/`DELETE settings/{key}` | baseline, own slug only | `{key, value}` stored verbatim as setting `pkg:{slug}:{key}`; key `^[a-z0-9][a-z0-9._-]{0,63}$`, value ≤ 64 KB JSON; no package header → 422 `sdk.package_required` |
| `GET packages`, `GET packages/{slug}` | baseline | public manifest fields: slug, name, description, icon, version, sdk, permissions, kind, protected, surfaces `{id, kind}` |
| `GET license/status` | baseline | same as `/api/licenses/status` |
| `GET p2p/contacts`, `GET p2p/contacts/search` | `p2p.contacts` | same as `/api/p2p/contacts*` |
| `POST p2p/contacts`, `PUT p2p/contacts/{id}/local-name`, `DELETE p2p/contacts/{id}` | `p2p.contacts.write` | same as `/api/p2p/contacts*` |
| `PUT appearance/skin` | `appearance.write` | same as `/api/desktop-preferences/skin` |
| `POST notifications`, `POST notifications/resolve` | baseline, own source | [`45-notifications.md`](45-notifications.md) |
| `notifications`, `feed`, `unread-count`, `read`, `delete`, `delivered`, `prefs` | `notifications.manage` | [`45-notifications.md`](45-notifications.md#api-for-the-notification-center) |

The `identify_package` layer reads `X-DLabsOS-Package`: absent means the kernel (full access), an unknown slug answers 403 `sdk.package_unknown`. A capability gate answers 403 `sdk.capability_missing` with `params.capability`. The header is declared by the caller itself, so it scopes honest packages; it is not authentication.

## Scheduled guest jobs

`Package::job(name, handler)` registers `handler(payload_json) -> Result<String, String>`; the core runs it as a `core_jobs` row of type `{slug}.{name}` (`dlabs_plugin_host::dispatch::package_job_type`), executed by the package job worker through `run-job`. A job enqueued by the guest itself goes through the SDK job capability; one the core starts on a timetable is declared in the manifest:

```json
"jobs": [
  { "name": "due-reminders",
    "schedule": { "cron": "0 8 * * *", "timezone": "local", "overlap": "skip" },
    "payload": {} }
]
```

| Key | Meaning |
|---|---|
| `name` | The `.job(..)` name; the queue type is `{slug}.{name}`. |
| `schedule` | Same `Schedule` map as a daemon's `schedule`: `cron` (5 fields) or `every` (`30s`, `5m`, `1h`), `timezone` `utc` (default) or `local`, `overlap` `skip`/`queue`/`parallel`, `timeout`. An unknown key is a boot warning, not a silent default. |
| `payload` | Passed verbatim as the handler's JSON string; absent means `null`. |

Registration happens in `dlabs_http::package_jobs` after the guests load: every enabled package whose `server/backend.wasm` exists and whose backend loaded gets its `jobs[]` on an in-process scheduler ticking every second. A due job is enqueued with the unique key `schedule:{slug}.{name}`, so an occurrence that is still pending is not stacked; the worker retries it with the usual backoff. Changing `jobs[]` in a manifest takes effect on the next boot, like every other manifest field.
