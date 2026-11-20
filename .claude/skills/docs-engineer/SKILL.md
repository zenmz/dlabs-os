---
name: docs-engineer
description: Add, move, or tidy documentation in the DLabsOS docs/ folder following the numbering and category conventions (00-reference, 10-planning, 20-research, 30-sessions). Use whenever the user asks to "update docs", "record this in the docs", "write a new research/plan doc", mentions docs/ directly, or after a significant architecture/structure change that needs recording, even if they do not name a docs file or folder.
---

# Docs Engineer: DLabsOS

Docs are strictly structured, not a free pile of markdown. Read [`docs/00-naming-convention.md`](../../../docs/00-naming-convention.md) when in doubt; this file is the practical summary.

## Rules of writing

- **English only** (docs, file names, identifiers). Indonesian exists only as a UI locale.
- **State, not history:** no phase tables, no "previously X now Y", no dates of corrections. Git keeps history. Real traps are written as limits that hold now.
- **No ADR file.** A decision is plain present-tense text (rule + one-sentence reason) in the doc that owns it; rejected alternatives go under a final `## Rejected alternatives` section.
- Start each doc with a 1-3 line summary (what it covers, when to read it). Prefer rules, tables, lists over prose. Headings use exact class/module/command names so `grep` lands on them.
- `docs/00-reference/` docs are updated in the same commit as the code/structure change.

## 0. Pick the repo first

Core `docs/` covers **only** the platform: desktop kernel, package system, P2P kernel, runner, license gate and trust chain. Docs describing one package's domain live in that package's repo (`plugins/{Name}/docs/`) with its `pending-work.yml`; its decisions go in the package README. Product plans without a package, session handovers, and client case work live in `.dlabs/` (machine-local, untracked).

## 1. Pick the folder

| Question | If yes, folder |
|---|---|
| Describes structure/code/architecture NOW (updated in place as code changes)? | `docs/00-reference/` |
| A plan/roadmap not yet (or partly) done? | `docs/10-planning/` |
| A snapshot research/analysis at one point in time? | `docs/20-research/` (created when a research doc exists) |
| Operational status / entry point for starting a work session? | `docs/30-sessions/` |

Reference = "the code is like this now"; planning = "the plan is this". Do not mix: when a plan is executed, move its content into `reference/` and delete the plan section.

## 2. Two numbering schemes

- **Ordinal, multiples of 10** (`00-`, `10-`, ...) for `00-reference/` and `10-planning/`: updated in place; the number is read order only. Insert with an in-between number (`15-x.md`); never renumber existing files.
- **Date prefix `YYYYMMDD-`** for `20-research/`: a snapshot; on re-research with a different result create a new file, never overwrite.
- Folder `README.md` is unnumbered (index, not part of read order).
- File names: English kebab-case.

**Split:** one file by default (< ~250 lines; split past ~400); sibling ordinal files for closely related parts; an ordinal folder + `README.md` for a cluster of >= 3-4 self-contained sub-topics (see the naming convention).

## 3. One fact, one place

Link to the owning doc instead of copying. Platform docs never enumerate concrete plugins/widgets/tools (see the naming convention).

## 4. Checklist after changing docs structure

1. Update the index table in **`docs/README.md`** (add/remove/change rows); it goes stale if forgotten.
2. After rename/move, check for broken links (from `docs/`):
   ```bash
   cd docs && for f in $(find . -name "*.md"); do dir=$(dirname "$f"); grep -oE '\]\([^)]+\)' "$f" | sed -E 's/^\]\(//; s/\)$//' | grep -v '^http' | while read -r link; do clean="${link%%#*}"; [ -f "$dir/$clean" ] || echo "BROKEN in $f -> $link"; done; done
   ```
3. Check whether the root `README.md` or `CLAUDE.md` mention a changed docs path; both often link into `docs/*`.
4. For an important new architecture doc, consider a pointer in this session's handover (`.dlabs/handovers/YYYYMMDD-NN-topic.md`), written on demand only.

## 5. Web research (`20-research/`) needs sources

A research file based on web search must have a `## Sources` section of links actually used (from `WebSearch`, never invented). If the research leads to an adopted architecture decision, record the decision in `00-reference/` and link the research file from there as input, not the reverse.
