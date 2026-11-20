# Daemon builds fail when the project path contains spaces (2026-11-19)

Plan, fix, and result for `daemon:sync` failing on paths like `D:\Joko\Project\Dlabs Projects\core`. Read when touching manifest token substitution in `DaemonManager` or `daemons/drunner/unit`.

## Problem

Every daemon whose build command uses a path token failed:

```
Build daemon "ai-chat" failed at `{RUNTIME}\.venv\Scripts\pip.exe install ...`:
'D:\Joko\Project\Dlabs' is not recognized as an internal or external command
```

Affects behavior of `php artisan daemon:sync`, `daemon:build`, and builds run by `drunnerd`. No UI change.

## Code paths

**PHP:** `DaemonBuildCommand.php:69` calls `DaemonManager::build()`; `DaemonManager::tokens()` (`:170`) fills `{ROOT}`, `{SOURCE}`, `{RUNTIME}` with absolute paths; `build()` (`:362`, `:397-400`) runs `Process::path($source)->run(strtr($cmd, $tokens))` through a shell (`/bin/sh -c` or `cmd /C`), so spaces split the command. `program`, `cwd`, `env` (`:480-496`) are argv, not shell strings: spaces are safe there and must NOT be quoted.

**Go (`drunnerd`):** `unit/token.go` `Token()` (same absolute values); `unit/parse.go:175` substitutes tokens in build commands, `:178-206` for `ready`, `program`, `cwd`, `env`; `build/build.go:63` runs each command via `shellCommand()` (`build/shell_unix.go` `/bin/sh -c`, `build/shell_windows.go` `cmd.exe /C`) with cwd = source folder (`build.go:65`).

Tokens used in manifest build commands: only `{RUNTIME}`, `{EXE}`, `{CARGO_OUT}` (from `widgets/AiChat`, `widgets/Metrics`, `daemons/p2p`, DCode, DMigrasi, DNetAdmin, DataTracert). `{EXE}` and `{CARGO_OUT}` never contain spaces.

## Design

Two copies must change together (PHP `DaemonManager`; Go `unit/token.go`, `unit/parse.go`), or `daemon:sync` and runner builds diverge.

- **Option A (rejected): quote token values on substitution.** Collides with manifests that already quote (P2P on Windows: `powershell -Command "Copy-Item -Force '{CARGO_OUT}/p2pd.exe' '{RUNTIME}/p2pd.exe'"`: added double quotes break the `-Command` string); `sh` and `cmd.exe` quoting differ, needing two identical quoting functions in PHP and Go.
- **Option B (chosen): in build commands, path tokens hold paths relative to the source folder.** Build commands always run with cwd = source folder, so `{RUNTIME}` becomes e.g. `../../../../storage/daemons/metrics`: only `..` and fixed folder names (`storage`, `daemons`, slug), never spaces. Self-quoting manifests keep working. Only `{ROOT}`, `{SOURCE}`, `{RUNTIME}` in build commands change; `program`, `ready`, `cwd`, `env` stay absolute. If no relative path can be formed (different drives), fall back to absolute.

## Implemented

- PHP: `DaemonManager::buildTokens()` and `DaemonManager::relativePath()`; `build()` uses build tokens for shell commands and absolute tokens for the `ready` check.
- Go: `unit.BuildToken()` in `unit/token.go`, used by `unit/parse.go` for the `build` field.
- Tests: `tests/Feature/Console/DaemonBuildPathSpasiTest.php` (file name is Indonesian pending a code-side rename), a new case in `DaemonTokenParityTest`, `TestBuildTokensRelativeToSourceSoSpacesCannotSplitTheShellCommand` in Go; `TestTokensSubstitutedInFivePlacesOnly` adjusted. With the fix removed, the PHP spaced-path test and two Go tests fail.
- Verified on the Windows machine: `php artisan daemon:build --slug ai-chat --slug metrics --slug p2p --force` works from the spaced path; the AI Chat venv was recreated from scratch and `pyvenv.cfg` records the correct absolute path; a deleted `p2pd.exe` was rebuilt identical to the cargo output. (Venv with a relative path and `Copy-Item` resolving relative to the process cwd both held.)
- PHP-Go value parity is not tested by running Go from PHP; instead the parity test checks both sides relativize the same tokens, and each side's test uses the same folder layout with the same result.

## Known limits

- `{HOME}` stays absolute; a build command using `{HOME}` with a spaced home would fail the same way (no manifest does).
- **Windows runner mangles quotes in build commands (open).** `build/shell_windows.go` passes the command to `exec.Command(cmd.exe, "/C", command)`; Go escapes `"` as `\"`, which `cmd.exe` does not read as an escape, so `-ldflags="-s -w"` reaches `go build` as `\"-s` (`invalid value "\"-s" for flag -ldflags`). Pre-existing: the Windows runner has never built daemons whose manifest uses quotes. The PHP path (`daemon:sync`, `daemon:build`) is unaffected. Usual fix: set `SysProcAttr.CmdLine` to the full command line on Windows so Go does not re-escape.
- Not done: Windows variants for DCode, DMigrasi, DNetAdmin, DataTracert daemons (in each plugin repo); runner autostart on Windows.
