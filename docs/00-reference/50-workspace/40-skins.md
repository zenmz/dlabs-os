# Runtime Skins

CSS-only theme packages overriding `--dlabsos-*` tokens at runtime, independent of light/dark mode. Tokens: [`30-design-system.md`](30-design-system.md).

| Axis | Attribute | Values | Managed by |
|---|---|---|---|
| Mode | `body[data-theme]` | `light`/`dark`/`auto` | `themeStore.js` ([kernel](00-desktop-kernel.md#theme-darklightauto)) |
| Skin | `body[data-skin]` | `default`/`{slug}` | `skinStore.js` |

A skin is an override layer over any mode; `default` = none. It reaches all UI only if components use tokens, not hardcoded values.

- Accent overlay: override brand tokens only (`--dlabsos-blue*`/`--dlabsos-green*`); luminance stays from the mode. Full override: color + radius + font + shadow.
- Do not override semantic tokens (`--dlabsos-danger`) away from reading as errors. `--dlabsos-radius-full` = circle; a skin may keep or zero it.

## Package

```
resources/themes/{slug}/
  manifest.json   # { "kind":"theme", "slug", "name", "version", "description", "swatch":[…] }
  theme.css       # body[data-skin='{slug}'] { --dlabsos-…: …; }
```

`swatch` = 1–3 preview colors.

## Loading (runtime, no rebuild)

`skinStore.js` (`resources/js/kernel/desktop/`): `skin` store + `setSkin()`; `applySkin()` sets `body.dataset.skin` and swaps `<link id="dlabsos-skin-css" href="/api/themes/{slug}/css">` (`default` removes both). localStorage = anti-flash cache; backend = truth. Booted from `Desktop.svelte`. The link loads after `app.css` and `body[data-skin]` is unlayered, so it wins without `!important`.

## Backend

- `ThemeController` (`app/Http/Controllers/Workspace/`): `index()` scans `resources/themes/*/manifest.json`; `css($slug)` serves `theme.css` (slug regex guard).
- `DesktopPreferencesController::showSkin/updateSkin`: `Setting` `desktop_skin`; valid = `default` or an existing theme dir.
- Routes (`routes/desktop.php`, `api`): `GET /api/themes`, `GET /api/themes/{slug}/css`, `GET|PUT /api/desktop-preferences/skin`.

## Lifecycle (`ThemePackager`, `app/Support/`)

| Command | Effect |
|---|---|
| `theme:pack {slug} {--output=}` | Zip the theme folder (root = `manifest.json` + `theme.css`). |
| `theme:install {zip} {--force}` | Extract to `resources/themes/{slug}` (zip-slip guard, `kind:"theme"`); no rebuild. |
| `theme:uninstall {slug} {--force}` | Delete folder; reset `desktop_skin` to `default` if active. |

Switcher: DSystem settings, category "Appearance". Catalog = `resources/themes/*/manifest.json`; no concrete skins listed here.
