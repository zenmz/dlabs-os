# Docs naming convention

Rules for naming folders and files in `docs/` and for how docs are written. Read before adding, moving, or renaming a docs file.

## Language and style

- Docs, file names, identifiers, comments, and messages are all English. Indonesian exists only as a UI locale (`resources/js/kernel/lang/id.json`, `lang/id`).
- Docs describe the **current state**, not a changelog: no phase tables, no "previously X, now Y", no "corrected on date". History belongs to Git. Real traps are written as limits that hold now.
- Docs under `00-reference/` are updated in the same commit as the code/structure change they describe.
- One fact, one place: link to the owning doc instead of restating.
- Start each doc with a 1-3 line summary of what it covers and when to read it.

## Two numbering schemes

| Scheme | Used for | Rules |
|---|---|---|
| Ordinal prefix `00-`, `10-`, `20-`, ... | Top-level folders and files in `00-reference/` and `10-planning/` (evergreen, read order matters) | Multiples of 10 leave slots for insertions (`15-x.md` between `10-` and `20-`). The number is read order only. Content is updated in place. A folder `README.md` is an index and carries no number. |
| Date prefix `YYYYMMDD-` | `20-research/` (point-in-time snapshots; folder may be absent or empty) | `YYYYMMDD-short-topic.md`, no dashes inside the date so alphabetical = chronological. Never overwrite: re-research with a different result gets a new dated file. If research leads to an adopted architecture decision, the decision is recorded in `00-reference/`. |

Ordinal = "state NOW, kept updated"; date = "a note at one point in time, not edited again".

## Scale: split file vs split folder

Move up a level only when the current one is cramped.

| Level | Form | Use when |
|---|---|---|
| 1. One file (default) | flat `NN-topic.md` in the category folder | The topic fits one skimmable file (about < 250 lines, one theme). |
| 2. Split FILE | sibling `NN-topic-x.md` files in the same folder, using free ordinal slots; no new README | The topic splits into closely related, lightweight parts. |
| 3. Split FOLDER | `NN-topic/` with `README.md` index + its own ordinal files (`00-`, `10-`, ...) | The topic is a cluster of >= 3-4 self-contained documents with their own contracts/gotchas/audience. The folder keeps the ordinal slot; its README is unnumbered. |

Pick by counting candidate documents and how independent each is; do not jump to level 3 for two files. Example of level 3: `00-reference/50-workspace/`.

## Other rules

- Root `docs/README.md` is unnumbered (GitHub/editors render it specially).
- `docs/README.md` is the single docs index; update its row whenever a docs file is added, moved, or deleted.
- File names are English `kebab-case`.
- After any rename/move, recheck relative links in other files:
  ```bash
  cd docs && for f in $(find . -name "*.md"); do dir=$(dirname "$f"); grep -oE '\]\([^)]+\)' "$f" | sed -E 's/^\]\(//; s/\)$//' | grep -v '^http' | while read -r link; do clean="${link%%#*}"; [ -f "$dir/$clean" ] || echo "BROKEN in $f -> $link"; done; done
  ```
- Per-session handovers are not docs: they live in `.dlabs/handovers/` (machine-local, untracked) as `YYYYMMDD-NN-short-topic.md` (`NN` = session order that day, from `01`), a new file each session, never overwritten. `docs/30-sessions/` holds only evergreen operational docs.
- **Platform docs never enumerate concrete plugins/widgets/tools.** `00-reference/50-workspace/` (kernel, plugins, widgets, design system, MCP) and `40-feature-map.md` describe the platform contract, not a catalog, because core `app/` has zero dependency on plugins/widgets and manual lists drift. Source of truth for catalogs is the filesystem: `plugins/*/manifest.json` (plugins, served by `GET /api/plugins`), `widgets/{Name}/frontend/*/manifest.json` (widgets), `app/{Plugins,Widgets}/*/Mcp/Tools/` (tools). Package detail lives in its README (`plugins/{Name}/README.md`, `widgets/{Name}/frontend/README.md`), which ships with `plugin:pack`/`widget:pack`. Platform docs point to the scan location, e.g. "Installed plugins = scan `plugins/*/manifest.json`; per-package detail in its README." Adding a plugin/widget means creating its README, not adding a row to platform docs. Enforced by `tests/Feature/DocsBoundaryTest.php` (every package needs a README; old enumeration table markers must not return).
