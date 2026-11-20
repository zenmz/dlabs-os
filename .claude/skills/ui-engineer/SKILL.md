---
name: ui-engineer
description: Build and change visuals in DLabsOS, the single Svelte workspace UI at / (kernel, dock, windows, plugins, widgets). Use whenever the user asks to create or change a component, window, styling, color, layout, or anything visual in this project, even if they only say "fix the look" or "this looks off" without saying "UI".
---

# UI Engineer: DLabsOS

There is **one UI**: the Svelte workspace at `/` (island architecture). There is no Blade/Alpine/Tailwind admin UI; the only Blade file is the shell `resources/views/workspace/index.blade.php`. Architecture: [`docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md).

## Where code lives

| Task | Location |
|---|---|
| Kernel shell, desktop, dock, window frame | `resources/js/kernel/` (`desktop/`, `components/`) |
| Plugin window | `plugins/{Name}/frontend/` |
| Widget surface | `widgets/{Name}/frontend/` |
| Global tokens and atoms | `resources/css/app.css` |

## Design: reuse the design system

Do not reinvent tokens or patterns. Use `@dlabsos/ui` primitives/atoms and `--dlabsos-*` tokens (theme-aware light/dark), never hardcoded hex. Atoms, tokens, and the 4-layer CSS architecture: [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md); skins: [`40-skins.md`](../../../docs/00-reference/50-workspace/40-skins.md). Extending the foundation (new primitive/token/motion) follows the additive process in the **engginer-buat-plugin-dlabsos** skill.

- Styling is Svelte-scoped `<style>` per component on top of shared tokens/atoms; windows from different packages must feel like one family.
- The window frame (drag, resize, minimize, traffic-light dots) is provided by the kernel; a plugin only fills its `App.svelte`.
- Check existing `@dlabsos/ui` components and the `dkit` gallery (`plugins/DKit/frontend/catalog/*.js`) before building a new one.
- User-facing strings go through `ctx.t()`/`t()` ([`90-i18n.md`](../../../docs/00-reference/50-workspace/90-i18n.md)).

## After changing visuals

Run `npm run build` (must be clean) then `php artisan octane:reload`. Function (navigation, state, forms, data, console errors) may be verified in the browser with the **qa-verification-engineer** skill. Composition, spacing, color, and animation timing are judged by the user; do not claim they are right from a screenshot.
