# Lock Screen & Welcome Wizard

Full-screen gates wrapping the desktop (`resources/js/kernel/desktop/`, kernel components, not plugins): Welcome Wizard (first run) and PIN Lock Screen.

**Not real auth.** The lock is a UX screen lock: the workspace binds `127.0.0.1:5758` without auth middleware ([architecture](../00-architecture.md)); anyone with terminal or `database/database.sqlite` access bypasses it. Only `verify` is throttled.

## Render gate (`Desktop.svelte`)

`DesktopController@index` inlines `window.__DLABS_BOOT__` (`{ onboarded, lockEnabled, idleMinutes, pinLength, displayName }`) before Svelte fetches anything (no flash).

```
{#if !$onboarded}   <WelcomeWizard/>
{:else if $locked}  <LockScreen/>
{:else}             <div class="desktop">…</div>
```

The desktop boots (plugin fetch, widgets, background) only when `onboarded && !locked`, once.

## State (`App\Models\Setting`)

| Key | Content | Written by |
|---|---|---|
| `lock_pin` | `{ hash, length }` (bcrypt) | `LockService::setPin` |
| `lock_idle_minutes` | idle → auto-lock (0 = off) | `LockService::setIdleMinutes` |
| `onboarding_completed` | `true` after wizard | `OnboardingController` |
| `user_display_name`, `workspace_name` | names | wizard |

## Backend

- `App\Services\LockService`: isEnabled/setPin/verify/disable/pinLength/idleMinutes.
- `LockController` (`Workspace/`): status/setPin/verify/disablePin/updateIdle. The hash never reaches the client; `verify` is `throttle:8,1`; change/disable requires the current PIN.
- `OnboardingController`: `complete()` saves name + optional PIN, sets `onboarding_completed=true`; idempotent. Theme/background go through existing prefs endpoints.

## Frontend

- `lockStore.js`: starts locked on every fresh load when a PIN exists; idle timer resets on pointer/keyboard activity, not armed while locked.
- `onboardingStore.js`: `onboarded` + `completeOnboarding()`.
- `LockScreen.svelte`: clock (`--dlabsos-fs-display`), `Avatar` + masked `PinInput`, blurred wallpaper (`backgroundStore`), shake on wrong PIN, fade on unlock (GSAP `@dlabsos/shared/motion`).
- `WelcomeWizard.svelte`: macOS Setup Assistant style on `BrandBackdrop`; intro with `DlabsLogo` + cycling greeting + light↔dark showcase; full-screen steps (name `user` → optional PIN `lock` → appearance `palette`); Continue bottom-center, Back top-left, slide+fade (respects reduced motion).
- `LockSettingsDialog.svelte`: set/change/disable PIN + idle, from the desktop context menu ("PIN settings…"); "Lock" appears when a PIN is active.

## Routes (`routes/desktop.php`, group `api.`, CSRF-exempt)

| Route | Purpose |
|---|---|
| `GET /api/lock/status` | `{ enabled, idleMinutes, length }` |
| `PUT /api/lock/pin` | set/change PIN (4–6 digits; change needs `current`) |
| `DELETE /api/lock/pin` | disable (needs `current`) |
| `PUT /api/lock/idle` | idle minutes 0–120 |
| `POST /api/lock/verify` | `{ ok }`; `throttle:8,1` |
| `POST /api/onboarding/complete` | name + optional PIN, mark done |

Tests: `tests/Feature/LockTest.php`, `tests/Feature/OnboardingTest.php`.
