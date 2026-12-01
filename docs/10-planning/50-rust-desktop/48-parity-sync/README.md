# Workplan: plugin parity sync R0-R6

Make the Rust port of DCode, DProject, DNote and DSpec, and of the packages built into core (DCalendar, DChat, DMarket, DNotify, DSystem; widgets AiChat, AiUsage, Battery, DCalendar, Greeting, Metrics, NotifyBell), behave and look the same as upstream at the refs below. The executor is Antigravity (`agy`), one task per commit, started with the prompt in [the executor section](#executor-antigravity). Read this file first, then the area file of the task you take.

## Upstream refs (pulled 2026-12-01)

| Repo | Rust checkout | Upstream ref | Head | Last ported | Not yet in Rust |
|---|---|---|---|---|---|
| core | `.` (branch `dev`) | `../core-ori/core` `main` | `5489788d` | `6328ae0` (S1.15) | 374 commits, 873 files; package-relevant subsets in [50](50-core-packages.md) and [60](60-dsystem-foundation.md) |
| DCode | `plugins/DCode` | remote `upstream` (`git.dlabs.id/dlabs-os/DCode`, push disabled) `upstream/main` | `ed32e6d` | `d953679` (S5.13) | 11 commits + frontend drift from S5.x ([20](20-dcode.md)) |
| DProject | `plugins/DProject` | remote `origin` `origin/main` | `79f6485` | `8211a5c` (S7.x, S9.1) | 22 commits + 36 stubbed routes ([30](30-dproject.md)) |
| DNote | `plugins/DNote` | remote `upstream` (`git.dlabs.id/dlabs-os/DNote`, push disabled) `upstream/main` | `376a6e7` | `e62d6d5` | 4 commits: teamspaces, Yjs co-editing, P2P images ([40](40-dnote-dspec.md)) |
| DSpec | `plugins/DSpec` | remote `origin` `origin/main` | `0763e5f` | `2c7b48c` (S6.x, S9.1) | 2 commits ([40](40-dnote-dspec.md)) |

Read upstream with `git -C plugins/X show <sha>`, `git -C plugins/X diff <base> <ref> -- <paths>`, and `git -C ../core-ori/core show <sha>`. Refresh before each wave: `git -C ../core-ori/core pull --ff-only`, `git -C plugins/X fetch <remote>`. If a ref moved, add tasks for the new commits first (R0.1).

## What "same" means

A package is at parity when all four hold. The parity script of R0.2 checks 1-3; 4 is a screenshot pass.

1. **Frontend:** every file under the package's `frontend/` (except `dist/`) and its frontend catalogs equal upstream byte for byte, except entries in [allowlist.json](allowlist.json). An allowlist entry names the file, the Rust host difference that forces it, and the task that owns it. Prefer changing the backend to match the upstream frontend over diverging the frontend.
2. **Backend:** every upstream route exists with the same method, path, status codes, validation messages and response shape; no handler returns a constant without doing the work; the meaningful upstream feature tests exist as Rust tests of the guest or core.
3. **Manifest:** user-visible fields equal upstream (`name`, `version`, `description`, `icon`, `category`, `storefront`, `settings`, `i18n`, windows and widget surfaces). Runtime fields (`backend` WASM, `permissions`, host capabilities) are Rust-specific and listed in the allowlist per package.
4. **Visual:** the screens a task lists look the same in the dev app as upstream does (upstream behavior is read from its code; screenshots of the Rust app go into the task's **Verify** report).

Why the tree check and not commit memory: S5.7 is marked done for "centered project switcher", yet `plugins/DCode/frontend/App.svelte` still has the old `.dc-add-picker` popover in the tab bar; upstream `2107a76` moved it to a centered `.dc-project-switch` popover in the window top zone. 43 DCode frontend files still differ from upstream.

## Found while planning

| Finding | Evidence | Task |
|---|---|---|
| DCode git, persona, schedule and open-project routes answer `{ok:true}` without doing anything (20 handlers: `git_unstage`, `git_discard`, `git_tag`, `git_branch`, `git_cherry_pick`, `git_revert`, `git_merge`, `git_reset`, `git_remotes`, `git_fetch`, `git_pull`, `git_push`, `tasks_dependencies`, `personas_update`, `personas_destroy`, `mission_control_running`, `open_projects_update`, `project_schedule_show`, `project_schedule_update`, `terminal_close`) | `plugins/DCode/src/routes_{git,tasks,state}.rs` | DC0 |
| DProject sharing, comments, time entries, search, UI state, workload, board order, role kinds, audit, assignment, outline import and weights are constant responses (36 handlers) | `plugins/DProject/src/routes.rs` | DP0 |
| P2P doc `change` events never reach packages: `dispatch_p2p_frame` forwards `mailbox`, `feed`, `signal` only, and no Rust package reads `p2p::doc` | `crates/dlabs-plugin-host/src/dispatch.rs` | R1.1 (blocks DN1, DP3) |
| A WASM guest cannot read the battery or provider usage files | upstream `widgets/{Battery,AiUsage}/Readers/*` read `ioreg`/`/sys`/WMI and CLI home folders | R1.2 (blocks W2, W3) |
| Upstream added a whole system foundation (settings store, DataRoot, encrypted volume, system operations queue, safe mode); DSystem's new panels depend on it | `../core-ori/core` `app/{Settings,DataRoot,SystemOps}`, `plugins/DSystem/frontend/components/{SettingsPanel,SystemOperationsPanel,VolumePanel,EnvConfigPanel}.svelte` | SY1-SY7 (wave R6), decision D-R1 |
| D13 still stands: no `dcode.audit_repo`, so DCode `audits/next`, `audits/{id}/complete` and DSpec audits stay honestly `unavailable` | [70-decisions-and-risks](../70-decisions-and-risks.md) | none |

## Area files

| File | Tasks | Scope |
|---|---|---|
| [10-tooling-and-platform](10-tooling-and-platform.md) | R0.x, R1.x | Refresh, parity script and allowlist, baseline report; P2P doc events to packages; host readers for battery and AI usage |
| [20-dcode](20-dcode.md) | DC0-DC9 | Stub handlers, centered project switcher, nested git repos, inline completion, tasks on DCode AI engines and workflow board, AI settings, models, full frontend convergence |
| [30-dproject](30-dproject.md) | DP0-DP7 | Stub handlers, sharing over P2P docs, authors, inbox, comment sync, catch-up and syncing state, themed dropdowns, DCode dependency mirror |
| [40-dnote-dspec](40-dnote-dspec.md) | DN0-DN4, DS1-DS2 | DNote teamspaces, Yjs co-editing, P2P images, title; DSpec member display name and SRS docs |
| [50-core-packages](50-core-packages.md) | K1-K9, CH1-CH6, MK1-MK2, CA1, W1-W5 | Kernel desktop UI and i18n, DChat calls/meetings/files, DMarket, DCalendar, widgets AiChat/AiUsage/Battery/Metrics/Greeting |
| [60-dsystem-foundation](60-dsystem-foundation.md) | SY1-SY7 | DSystem Appearance, settings, system operations, update dialog, encryption, safe mode; gated on D-R1 |

## Waves

| Wave | Tasks | Why this order |
|---|---|---|
| R0 | R0.1-R0.3 | The parity script is the acceptance check of every later task |
| R2a | DC1 | The owner's visible complaint: DCode project switcher not centered |
| R1 | R1.1, R1.2 | Platform pieces that DNote, DProject and two widgets need |
| R2 | DC0, DC2-DC9 | DCode backend honesty first, then features, then full frontend convergence |
| R3 | DP0-DP7 | DProject stubs, then the 22 commits |
| R4 | DN0-DN4, DS1-DS2 | DNote teamspaces need R1.1; DSpec is small |
| R5 | K1-K9, CH1-CH6, MK1-MK2, CA1, W1-W5 | Built-in packages and kernel UI |
| R6 | SY1-SY7 | Only the parts D-R1 approves |

## Decisions the owner must make

| Id | Question | Default if unanswered |
|---|---|---|
| D-R1 | Which system-foundation parts come to Rust: settings store UI, system operations queue, encrypted DataRoot volume (hdiutil/gocryptfs), safe mode, `.env` import/retire (Rust has no `.env` flow)? | Port SY1 (Appearance), SY2 (settings list over the existing settings tables) and SY3 (operations: update, rebuild, reboot over the Rust updater); leave volume encryption, `.env` retire and runner-update `unavailable` with honest errors |
| D-R2 | DChat group meetings: upstream ships both Cloudflare Realtime SFU (`c2aab209`) and a direct mesh (`00df9d5e`). Port both or mesh only? | Mesh only; SFU route answers `unavailable` until a Cloudflare account is configured in settings |
| D-R3 | AiUsage reads Claude, Codex, Antigravity and OpenCode usage files from the user's home. Allow the host reader to read those paths? | Yes, read-only, the exact upstream paths |

## Rules for the executing agent

All rules of [46-upstream-sync](../46-upstream-sync/README.md#rules-for-the-executing-agent) apply. In addition:

- **Parity is the acceptance check.** A task is `done` only when `node scripts/parity/check.mjs --package <X> --files <its files>` shows no unexplained difference for the files the task owns, and its routes are in the route report.
- **No constant responses.** A handler either does the work, or answers an honest error (`503 {status:"unavailable", reason}` or the upstream error shape) and the task lists it under **Remaining**.
- **Upstream remotes are read-only.** `upstream` remotes in DCode and DNote have their push URL set to `DISABLED`. Push to `github` (DProject, DSpec, DNote) or `origin` = GitHub (DCode). Never push to `git.dlabs.id`. Core pushes `git push github dev` and `git push github dev:main`.
- **Never run `dlabs-server package uninstall`** on a workspace package: it deletes `plugins/X`.
- **Frontend builds:** after editing a package frontend run `node scripts/build-package-frontend.mjs plugins/X` (a stale `frontend/dist` overrides `public/build`), then `pnpm build` for kernel changes.
- **Dev app for screenshots:** `DLABS_ENABLE_PACKAGES=dcode,dvault ./target/debug/dlabs-os --profile dev` (core on `127.0.0.1:15758`). Start it detached; never kill a shell that owns a running app.
- **No tags, no releases.**

## Executor (Antigravity)

Prompt file: `.dlabs/prompts/parity-sync-antigravity.md` (machine-local). Start one session per wave from the repo root:

```bash
cd /Users/zen/Dlabs/DApps/core
agy --add-dir ../core-ori/core --mode accept-edits -i "$(cat .dlabs/prompts/parity-sync-antigravity.md)

Wave: R0"
```

Use `--continue` to resume a wave. The agent reports after each task: id, files, Verify commands and results, commit hash, **Remaining**.
