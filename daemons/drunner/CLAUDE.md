# Working in `daemons/drunner/`

How to work here and what trips you. Architecture, unit contract, and limits: [`README.md`](README.md), [`docs/00-reference/35-process-runner.md`](../../docs/00-reference/35-process-runner.md).

## Nature of this package

Nearly every defect has one shape: something looks like it runs but does not, or runs twice, silently. Found only by tests or proof scripts:

| Defect | Symptom |
|---|---|
| `batal` used as the "is running" marker | unit that gave up on crashloop cannot be revived: `start` answers ok, does nothing |
| log reader guessed rotation from file size | truncate-then-grow to the old position looks unchanged; lines skipped with no error |
| fallback slug from the parent folder | every broken dropin in `units.d/` is named `units.d`: false slug clash |
| one `unit_state` column carrying two questions | `stop` inserted `dikelola` 0, read as "released by operator": `start` ran nothing and blamed launchd |

## Rules

### 1. Every proof needs its comparison control
`stop-group-proof.sh` first proves the fixture is dangerous (parent TERMed alone → child survives), then that the runner kills the group. Same for each guard:
- crashloop: identical unit with a loose threshold must NOT enter crashloop
- health: identical unit with a long grace must NOT restart
- scanner: "changed is applied" vs "unchanged keeps the same PID"; "briefly broken ignored" vs "left broken stays `broken`"
- adoption: forge the record; the runner must neither adopt nor kill the process

### 2. Sabotage must apply; runtime dir must be empty
- A sabotage whose pattern does not match changes nothing and the script stays green: sabotage scripts must fail hard if the pattern is not found.
- A runtime dir inherited from a previous round hits the crash-loop threshold on the first attempt (the counter reads persistent history on purpose). Call `siapkan_rt` in every script.
- Commit first, then sabotage (`git checkout --` restores HEAD, not the working state).

### 2b. A two-door safeguard cannot be proven by removing one
Removing group signal delivery in `Hentikan` left `stop-group-proof.sh` green: the `SIGKILL` sweep (second door) killed the child. Trace which path saved the case before calling a guard unneeded. A no-op `Ekor.Ulang()` reddens `go test` but not `log-proof.sh`; its unit test locks it.

### 3. Do not work around inconvenient properties
| Inconvenience | Why it stays |
|---|---|
| 15 s wait before a second runner starts after SIGKILL | abruptly dead processes do not release locks; deleting the lock in tests tests a path production never takes |
| a unit with a launchd plist is not run | launchd reads the plist at login; two processes on one port raise no error. The gate reads FILE EXISTENCE, not a hand-filled list that can drift |
| clean runner stop = units stop | alternative leaves unsupervised orphans; rebuilding cuts everything briefly |
| runner never writes plists | two writers = no authority; recovery via `daemon:sync` |
| manifest changes need two reads | non-atomic editor writes would stop a healthy daemon |
| scanner polls instead of fsnotify | must detect NEW package dirs: one kqueue fd per parent directory to save five globs |
| `drunner` has no `daemon` block | a runner supervising itself cannot stop itself |

### 4. Limits and skips are REPORTED
Do not weaken: a broken manifest appears as a unit marked `broken`; a slug clash holds both units with both manifest paths; discarded process records are logged; `requires` on an unknown unit is reported; `setara-plist-proof.sh` demands equal slug SETS from both readers and FAILS if zero slugs were checked.

### 5. Fingerprint
`Unit.Sidik()` holds only argv, cwd, env; restart policy, health, log rotation stay outside (applied next round without cutting a healthy process). A new field that requires rerunning the process must enter the fingerprint. It must be stable against Go map order, or every `reload` restarts everything. `temu.Cap` (scanner) MUST include policy too: a cap blind to a field never loads it; an unstable cap makes every tick look like a change.

## Work loop

```bash
cd daemons/drunner
gofmt -w . && go vet ./... && go test ./... -count=1
go build -o ../../storage/daemons/drunner/drunnerd .
fixture/setara-plist-proof.sh          # read-only, needs PHP
for s in stop-group adopsi reload pindai crashloop sehat lompat otomatis log urutan doctor; do
  fixture/$s-proof.sh || echo "MERAH: $s"
done
```

Run scripts only after a build whose exit code was checked (a stale binary reads as "guard not needed"). `go test` caches by source file: tests reading other files need `-count=1`.

## Pitfalls that already bit

| Pitfall | Symptom |
|---|---|
| `grep -q "$pattern"` without `-F --` | pattern like `->` read as an option; RED on correct code |
| flags after positional args | Go `flag` stops at the first non-flag: `ambil-alih tidur --root X` ignores `--root` |
| `BASH_SOURCE` in zsh | run fixtures with `bash`, do not `source` them |
| `kill -TERM -$PGID` in a test script | background jobs share the script's group: you kill yourself |
| clean runner stop, then sabotaging the process record | clean stop deletes the record; sabotage never applies |
| `kill -STOP` as machine sleep | it does not freeze the monotonic clock; a wall−monotonic guard cannot be proven by any script here |

New guarantee → add its limit to the README's Stated limits.
