---
name: engginer-buat-plugin-dlabsos
description: End-to-end engineering playbook for building and changing DLabsOS workspace features (route /): plugins (plugins/{Name}), widgets (widgets/{Name}), onboarding/lock surfaces, and extending the @dlabsos/ui design system (new primitives/tokens/motion). Covers the real work loop build -> octane:reload -> test -> verify, theme/animation/CSRF/Setting conventions, and adopting polished UX. Use whenever the user asks to build or change a plugin, widget, window, panel, screen (lock/wizard/splash), a foundational @dlabsos/ui component, or complains about look/animation/theme in /workspace, even if they only say "build feature X", "this looks off", "add primitive Y", or "polish the animation". Always follow the build -> reload -> verify loop; never call something working because the code reads correctly.
---

# Engineer DLabsOS: build plugins and workspace features

How to take a DLabsOS feature from zero to verified, beyond file structure. For the **plugin skeleton** (folder, ServiceProvider, `mount`/`unmount` contract, packaging) use the **`plugin-engineer`** skill; this one layers engineering discipline on top: build/verify loop, easily missed conventions, and extending `@dlabsos/ui`.

For architecture context, read [`docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md) (workspace index) and [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md). `docs/00-reference/` is the maintained source of truth; fix stale parts in the same commit.

## Non-negotiable repo rules

- **Single-user, localhost.** No auth/RBAC/multi-tenancy. The lock-screen PIN is a UX privacy gate, not auth (API stays open).
- **This machine is production.** Never run `bin/install.sh`. Do not restart Supervisor/DB from the panel (`supervisorctl` can hang -> Octane workers saturate -> panel down). Verify in ways that do not disturb running processes.
- **Core (`app/`) has zero dependency on plugins and widgets.** Abstract through interfaces (`App\Contracts\*`); no plugin logic in core `app/Services/`.

## Work loop: build -> reload -> test -> verify

Skipping a step lets bugs through.

1. **`npm run build`** after every Svelte/CSS/JS change; it must be clean (also catches Svelte compile errors).
2. **`php artisan octane:reload`** is REQUIRED after the build. Octane workers (FrankenPHP, port 5758) cache the Vite manifest; without reload the page is blank / assets 404.
3. **Backend tests** with Pest when touching a controller/service: `php artisan test --filter=NameTest`. Repo style = PHPUnit class + `use RefreshDatabase` (in-memory SQLite). Cover happy path, validation (422), edges (throttle 429, no hash leaking into responses).
4. **`vendor/bin/pint`** on changed PHP files.
5. **Verify behavior:**
   - **Iterative visual/UX changes** (color, layout, feel) -> a clean `npm run build`, then stop; the user judges in the browser. Do not screenshot for matters of taste.
   - **Non-visual functional bugs** (wrong logic/data, runtime error, "feature does not show") -> open the browser (claude-in-chrome) to prove it: navigate localhost:5758, screenshot, `read_console_messages` (error pattern). Automation tabs throttle CSS transitions when unfocused; do not mistake "frozen" for a bug; prove logic via `getComputedStyle` if needed.
   - **Complex interactive features** (drag/pointer/timers/PIN input/sequenced animation) -> green build/tests are not enough. Have an **Opus** subagent review the implementation (race/edge/focus/leak) and fix real findings before reporting done.

## Reuse and extend `@dlabsos/ui` (additive)

For common UI patterns, reuse `@dlabsos/ui` primitives/atoms (import via barrel `@dlabsos/ui`, helpers via `@dlabsos/shared`); never copy CSS or hardcode hex. Atom/component detail: [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md).

When a needed primitive/token is missing, extend the foundation instead of a local one-off. The contract is **additive and backward compatible** (never change/remove existing props; stable API across installs). Steps (as used for `PinInput`, display tokens, and the `motion` module):

1. **Component** -> `resources/js/kernel/components/ui/{primitives|layout|feedback|brand}/Name.svelte`, wrapping `.dlabsos-*` atoms + tokens; export from barrel `ui/index.js`.
2. **Token** -> add `--dlabsos-*` in the `body` block of `resources/css/app.css` (and `body[data-theme='dark']` if it differs). Scales are tokens, not literals; `rem` units (not `px`, except hairline borders, pixel-space math, Lucide icon sizes).
3. **Helper/animation** -> `resources/js/kernel/components/*.js` (alias `@dlabsos/shared/*`). Animate through `@dlabsos/shared/motion` presets (GSAP: `dur`/`ease`/`shake`/`drawStroke`), not scattered easing numbers.
4. **Icon** -> register in `resources/js/kernel/components/icons.js` (key -> Lucide), use `<Icon name="..." />`; no cross-platform emoji.
5. **Catalog** the component in the **`dkit`** gallery (`plugins/DKit/frontend/catalog/*.js`), declaratively (id/name/description/backedBy/variants/props). If the preview needs a special container (e.g. full-screen absolute), special-case it in `PreviewPanel.svelte`.
6. **Document** it in `30-design-system.md` in the same commit.

**A new `@dlabsos/ui` primitive/component is not done until: (a) barrel export in `ui/index.js`, (b) a `dkit` catalog entry, (c) a row in `30-design-system.md`.** Skipping the `dkit` catalog is the most common omission: without it the component is invisible in the live gallery and reuse dies. If only one fits, do the barrel first; the target is all three.

## Conventions and easily missed gotchas

- **Light/dark theme** is driven by `themeStore.js`, which sets `document.body.dataset.theme`. Components only use `var(--dlabsos-*)` tokens and follow automatically. Do not set `data-theme` yourself or read the theme manually. Theme switching is OS-smooth (temporary `theme-transition` class in app.css); for image/gradient crossfades (not transitionable) use two layers + opacity.
- **Honor `prefers-reduced-motion`** for any animation (parallax, aurora, auto-cycle): provide a non-animated path.
- **CSRF differs between core routes and plugin/widget routes.** Routes in `routes/desktop.php` are in the `web` group, so `api/*` endpoints called via `fetch` MUST be listed in `validateCsrfTokens(except: [...])` in `bootstrap/app.php` (e.g. `api/lock/*`, `api/onboarding/*`, `api/desktop-preferences/*`); forgetting gives 419. Plugin/widget routes registered via `loadRoutesFrom()` in the ServiceProvider are outside the `web` group: no CSRF, and they must NOT be added to `except` (see `plugins/DTabula/routes.php`, which has POST/PUT/DELETE without an except entry). New plugin -> do not touch except; new core endpoint in `desktop.php` -> must add. Plugin routes using route-model-binding must explicitly attach `SubstituteBindings` (not automatic as in web routes).
- **State persistence by data shape.** Single preferences/flags (theme, PIN, "onboarding done") -> key-value `App\Models\Setting` (`value` cast array; `Setting::updateOrCreate(['key'=>K],['value'=>V])`), no one-row tables. Collections (notes, tasks, transactions) -> the plugin's own tables in `plugins/{Name}/database/migrations/`, table prefix `{slug}_`, loaded with `loadMigrationsFrom` in the ServiceProvider; core stays dependency-free.
- **Anti-flash on gated boot** (lock/onboarding): inject initial state inline into the Blade shell (`window.__DLABS_BOOT__ = @json($boot)`) so the frontend knows the state BEFORE any fetch. `@json($x ?? [array literal])` can break the Blade parser; set the default in the controller and use plain `@json($boot)`.
- **Widget vs plugin.** A widget is a persistent desktop surface (rail/overlay/window) with the `mountSurface`/`unmountSurface` contract, loaded through the `kernel/widgetLoader.js` registry (the kernel never hard-imports features). A full-screen layer covering the desktop (lock/wizard) is a kernel component in `Desktop.svelte`, not a widget. Detail: [`20-widgets.md`](../../../docs/00-reference/50-workspace/20-widgets.md).
- **Daemons belong to their package** (run by `drunnerd`, built via `daemon:sync`), but `daemon:sync` does NOT rebuild an existing Go binary: after changing daemon source, build manually to the runtime path and restart; do not trust a "built" message.

## Adopting polished UX

When copying another product's pattern, research its real behavior first (WebSearch/WebFetch), adopt it with `@dlabsos/ui` tokens, and keep boldness to one signature element. Visual taste is the user's call.

## When done

1. Verify per the loop above (interactive -> Opus review; functional -> browser proof; visual -> clean build + user judges).
2. Update the relevant `docs/00-reference/50-workspace/*` and the `docs/README.md` index (or delegate to the **docs-engineer** skill). A new plugin gets its own README (`plugins/{Name}/README.md`); never add a row to platform docs.
3. If it will be shared: remind about `php artisan plugin:pack {slug}` / `widget:pack {slug}` (+ install/uninstall). `@dlabsos/*` are peer deps and are not zipped.

## Quick references

- Plugin skeleton per file and packaging -> **`plugin-engineer`** skill.
- Interactive browser verification -> **`qa-verification-engineer`** skill.
- Representative plugin: `plugins/DTabula/` (sidebar/list/detail, reuses `DatabaseService`). Minimal frontend-only skeleton: `plugins/DKit/` (just `manifest.json` + `frontend/`).
- Gated kernel feature example (lock/onboarding, boot state, render gate, new primitive+token+motion): [`60-lock-onboarding.md`](../../../docs/00-reference/50-workspace/60-lock-onboarding.md).
