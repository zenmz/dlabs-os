# CLAUDE.md: DChat package (`dchat`)

One DLabsOS package, not a standalone app: repo = installed folder = `.zip` (`manifest.json` at root, flat PHP, `frontend/`, `daemon/{slug}/` if present).

## Working here

- **No host in this repo.** Run and test inside a core install (`dlabs-os/core`); PHP tests in `Tests/` are run by the host (`plugins/*/Tests`).
- Clone into core: `git clone git@git.dlabs.id:dlabs-os/DChat.git plugins/DChat`. Folder name **must** be `DChat` (PSR-4 `App\Plugins\DChat` derives from it).
- After `frontend/` changes: `npm run build` then `php artisan octane:reload` on the host (the package ships as source).
- Ship: `php artisan plugin:pack dchat`, then `plugin:install` on the target.

## Platform rules

- Dialogs/confirmations via `ctx.ui.confirm`/`ctx.ui.dialog`; no custom modals.
- Use core tokens (`@dlabsos/ui`, `@dlabsos/shared`); custom styles only for package-specific needs.
- Cross-node messages via `ctx.p2p.mailbox`, no own ALPN. A mailbox consumer **must** have a server-side listener (`php artisan p2p:listen` ACKs for all apps); a browser-only listener loses messages once the tab closes.
- Core has 0 dependency on packages: deleting this folder must not break boot.

## Conventions

- Code, identifiers, comments and docs in **English**.
- Comments: default none; only a non-obvious WHY, one line, no history narration (`tests/Feature/CommentConventionTest.php` on the host).

Platform contract: core `docs/00-reference/50-workspace/10-plugins.md`. Package docs start at [`README.md`](README.md).
