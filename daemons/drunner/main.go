// drunnerd — one runner for every DLabsOS process.
//
// It discovers for itself what can be run (core, plugin and widget manifests, plus the
// units.d directories), runs it, watches it, and serves its state over HTTP. The point is
// to leave exactly ONE launchd plist on this machine instead of one plist per daemon.
package main

import (
	"flag"
	"fmt"
	"os"
	"path/filepath"

	"drunnerd/supervise"
	"drunnerd/unit"
)

const version = "0.1.0-dev"

const (
	exitOK       = 0
	exitError    = 1
	exitUsage    = 2
	exitKunciAda = 3
)

var activeSubs = "drunnerd"

func main() { os.Exit(run(os.Args[1:])) }

func run(args []string) int {
	if len(args) == 0 {
		usage()
		return exitUsage
	}
	sub, sisa := args[0], args[1:]
	activeSubs = sub

	switch sub {
	case "serve":
		return cmdServe(sisa)
	case "status":
		return cmdStatus(sisa)
	case "start", "stop", "restart", "run":
		return cmdAction(sub, sisa)
	case "logs":
		return cmdLogs(sisa)
	case "riwayat":
		return cmdHistory(sisa)
	case "reload":
		return cmdReload(sisa)
	case "doctor":
		return cmdDoctor(sisa)
	case "ambil-alih":
		return cmdTakeOver(sisa)
	case "kembalikan":
		return cmdHandBack(sisa)
	case "version", "-version", "--version":
		fmt.Printf("drunnerd %s\n", version)
		return exitOK
	case "help", "-h", "--help":
		usage()
		return exitOK
	default:
		fmt.Fprintf(os.Stderr, "drunnerd: unknown subcommand: %q\n\n", sub)
		usage()
		return exitUsage
	}
}

func failed(f string, a ...any) int {
	fmt.Fprintf(os.Stderr, "drunnerd %s: %s\n", activeSubs, fmt.Sprintf(f, a...))
	return exitError
}

// --- flags shared by every subcommand ---

type common struct {
	akar       *string
	runtimeDir *string
	dirPlist   *string
	alamat     *string
}

func commonFlags(fs *flag.FlagSet) *common {
	akarBawaan := os.Getenv("DRUNNER_ROOT")
	if akarBawaan == "" {
		if exe, err := os.Executable(); err == nil {
			if a, ok := unit.RepoRoot(filepath.Dir(exe)); ok {
				akarBawaan = a
			}
		}
	}
	if akarBawaan == "" {
		if wd, err := os.Getwd(); err == nil {
			if a, ok := unit.RepoRoot(wd); ok {
				akarBawaan = a
			}
		}
	}

	u := &common{
		akar: fs.String("root", akarBawaan, "repo root (where artisan and daemons/ live)"),
		alamat: fs.String("addr", defaultEnv("DRUNNER_ADDR", "127.0.0.1:3034"),
			"runner HTTP address"),
	}
	u.runtimeDir = fs.String("runtime-dir", os.Getenv("DRUNNER_RUNTIME_DIR"),
		"state and token directory (default: {ROOT}/storage/daemons/drunner)")
	// Exists so the proof scripts can exercise the "do not run a unit still held by
	// launchd" rule without touching this machine's ~/Library/LaunchAgents — that folder
	// holds plists for daemons that are genuinely live.
	u.dirPlist = fs.String("launch-agents-dir", os.Getenv("DRUNNER_LAUNCH_AGENTS_DIR"),
		"launchd plist directory (default: ~/Library/LaunchAgents)")
	return u
}

func (u *common) resolve() (akar, runtimeDir string, err error) {
	akar = *u.akar
	if akar == "" {
		return "", "", fmt.Errorf("repo root not found — pass --root")
	}
	if a, err := filepath.Abs(akar); err == nil {
		akar = a
	}
	runtimeDir = *u.runtimeDir
	if runtimeDir == "" {
		runtimeDir = filepath.Join(akar, "storage", "daemons", "drunner")
	}
	if u.dirPlist != nil && *u.dirPlist != "" {
		supervise.LaunchAgentsDir = *u.dirPlist
	}
	return akar, runtimeDir, nil
}

func defaultEnv(kunci, bawaan string) string {
	if v := os.Getenv(kunci); v != "" {
		return v
	}
	return bawaan
}

func usage() {
	fmt.Fprint(os.Stderr, `drunnerd — DLabsOS process runner

Usage:
  drunnerd <subcommand> [flag]

Subcommands:
  serve         Start the runner: discover units, run and watch them, rescan
                manifests periodically, serve HTTP + SSE. Only ONE instance may
                run; a second one exits with code 3 without waiting.

  status        Show units and their state. Also works while the runner is not
                running — it then shows discovery results only, and says so
                instead of disguising it as "everything is down".

  start|stop|restart <unit>
                Change the state of one unit through the running runner.

  run <unit>    Start a oneshot unit now, outside its schedule. The next
                schedule does NOT shift because of it.

  logs <unit>   Fetch the last lines of a unit's log.
  riwayat <unit>
                Run history of a unit: start, duration, exit code, cause.
  reload        Re-discover manifests right now, without waiting for the
                periodic scanner. Units whose fingerprint did not change are
                NOT restarted.

  doctor        Check manifests without running anything: broken units, slug
                clashes, requires pointing at unknown units, requires cycles,
                and port and socket collisions.

  ambil-alih <unit>
                Move a unit from launchd to the runner: boot out its old
                plist, delete the plist, then run it here.
  kembalikan <unit>
                The reverse. Restore its plist with:
                php artisan daemon:sync --slug=<unit>

Common flags:
  --root         repo root (default: derived from the executable path)
  --runtime-dir  state and token (default: {ROOT}/storage/daemons/drunner)
  --addr         runner HTTP address (default: 127.0.0.1:3034)
  --jeda-pindai  manifest scan interval (default: 5s; 0 disables it)

Run "drunnerd <subcommand> -h" for each subcommand's flags.
`)
}
