# CLAUDE.md

Guide for Claude Code in this repo (`dlabs-os/core`). Docs index: [`docs/README.md`](docs/README.md).

## Touching X? Read Y

| Touching | Read |
|---|---|
| Architecture, request flow, core boundaries | `docs/00-reference/00-architecture.md` |
| Folder layout, DB schema, runtime paths | `docs/00-reference/10-structure.md`, `20-database.md`, `30-runtime-paths.md` |
| Daemons, `drunnerd`, manifest `daemon` block | `docs/00-reference/35-process-runner.md` |
| Desktop kernel, plugins, widgets, design system, i18n | `docs/00-reference/50-workspace/README.md` |
| P2P (`p2pd`, mailbox) | `docs/00-reference/50-workspace/70-p2p/README.md` |
| Licensing, trust chain | `docs/00-reference/60-licensing/README.md` |
| Native release, updates, Docker test harness | `docs/00-reference/75-native-release.md`, `80-updates.md`, `70-docker-test-harness.md` |
| Machine ops (Supervisor, Octane recovery) | `docs/30-sessions/10-session-context.md` |
| One package | `plugins/{Name}/docs/` + its README/CLAUDE.md |
| Docs naming | `docs/00-naming-convention.md` |
| Open work | `.dlabs/handovers/pending-work.yml` (machine-local, untracked); packages: `plugins/{Name}/docs/pending-work.yml` |

## Rules

- **Single-user, localhost.** No auth/RBAC/multi-tenancy. Runs on macOS, Linux, Windows.
- **This machine is production.** Do not run `bin/install.sh` or restart Supervisor without review.
- **One UI: the Svelte workspace at `/`** (island architecture). No Blade/Alpine.
- **Domain code belongs to its package, not `app/`.** Core has zero dependency on plugins/widgets; use interfaces, events, or registries. Plugins in `plugins/{Name}/`, widgets in `widgets/{Name}/`, daemons in `{package}/daemon/{slug}/`.
- **Each custom package has its own repo**; the folder here is the clone and the folder name must equal the repo name (PSR-4). Built-in packages (`"protected": true`) live in core.
- **Knowledge follows its domain**: package docs and registers in the package repo; core `docs/` covers the platform only. Platform decisions go in the owning `docs/00-reference/` doc, package decisions in the package README/`docs/`; update the relevant doc in the same commit.
- **Rust `daemons/p2p/` is a kernel, not domain logic.** No plugin semantics in Rust; use `ctx.p2p.mailbox`. P2P + Worker presence work proceeds autonomously without per-step confirmation.
- **Cross-OS core code.** No POSIX tools via shell: `command -v` -> `App\Support\BinaryFinder`; `exec('rm -rf ...')` -> `deleteTestDirectory()`; `exec("cd $dir && ...")` -> `runInDirectory()` (both in `tests/Pest.php`; `cd` without `/d` does not change drive in cmd.exe). Split PATH with `PATH_SEPARATOR`. Guarded by `tests/Feature/CrossOsConventionTest.php` (core only).
- **User-facing strings go through `t()`/`ctx.t()`** (`docs/00-reference/50-workspace/90-i18n.md`).
- **Test scope follows what you touched**: core -> `composer test:core`; one package -> `php artisan test plugins/{Name}/Tests`. Full `composer test` only on request. Image builds never run tests.
- **Browser verification covers UI function, not visual feel**: navigation, state, forms, data, console errors you may test yourself; composition, spacing, color, animation timing are judged by the user. Close tabs you opened. Never time performance with headless-browser automation (hidden tabs throttle timers and rAF).
- **Interactive features and kernel code need multi-pass review** before commit; one pass is not enough.
- **Concurrent agents share the worktree.** Commit with explicit pathspecs; never `git checkout -- .`, `reset --hard`, `clean`, `stash`, or `add -A`.
- **Handover on demand**, only when work must be continued: one new file per session in `.dlabs/handovers/`, never overwriting old ones. `pending-work.yml` holds active items only; finished items are removed.

## Language & comments

- **Everything is English**: file names, identifiers, comments, test names, messages, docs. Indonesian exists only as a UI locale (`resources/js/kernel/lang/id.json`, `lang/id`).
- Comments: default **none**; only a non-obvious WHY, **one line**. No history narration; no invariant claims without code enforcing them (`tests/Feature/CommentConventionTest.php`).
- Exception: `plugins/DMigrasi/daemon/dmigrasi/` (Indonesian legacy code and comments) - read its `CLAUDE.md` first.

## Commands

```bash
composer run dev       # serve + queue + pail + vite
composer test:core     # Core testsuite (OS only)
composer test:packages # Packages testsuite
php artisan test plugins/{Name}/Tests   # one package
vendor/bin/pint        # code style
npm run build          # build frontend; must be clean after Svelte/CSS changes
php artisan plugin:pack|plugin:install|plugin:uninstall {arg}
php artisan widget:pack|widget:install|widget:uninstall {arg}
php artisan daemon:sync                 # build daemon artifacts + reload runner
php artisan core:bundle                 # assemble native release artifact
php artisan runner:install              # register drunnerd with launchd/systemd/Task Scheduler
```

Tests: Pest 4, in-memory SQLite (`phpunit.xml`). Pint default Laravel preset.

## Architecture in brief

Laravel = single-user control plane (SQLite, no active auth). The Svelte workspace at `/`
loads plugins via `pluginLoader.js` and widgets via `widgetLoader.js`; the kernel never
hard-imports concrete features. Daemons belong to their package and run under `drunnerd`;
Supervisor remains for per-project DWebEnv processes. Core keeps only what every node
needs: license gate (`app/Licensing/`), key custody (`app/KeyVault/`), order substrate
(`app/Commerce/`), and `app/Mcp/`. Details: [`docs/README.md`](docs/README.md).
