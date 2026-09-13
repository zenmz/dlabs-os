// Package build runs a unit's build steps.
//
// Its behaviour mirrors DaemonManager::build() so the artefact produced by the runner and
// the one produced by `php artisan daemon:sync` are identical: cwd is always {SOURCE} (the
// manifest's cwd field applies at RUNTIME only, never at build time), PATH comes from
// BuildPath, and the commands go through a shell because the existing manifests carry
// quoting such as -ldflags="-s -w".
package build

import (
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"

	"drunnerd/unit"
)

// Must match DaemonManager::BUILD_TIMEOUT_SECONDS in PHP. This is a fence against a build
// that hangs, not a speed budget: the one Rust daemon here compiles --release with LTO, and
// from a cold cache that runs past ten minutes.
const PerCommandTimeout = 3600 * time.Second

type Result struct {
	Dijalankan bool // false = skipped because the artefact already exists
	Alasan     string
}

// Build prepares a unit's artefact. Returns Dijalankan=false when `ready` points at a file
// that already exists and paksa=false.
func Build(ctx context.Context, akar string, u unit.Unit, paksa bool) (Result, error) {
	source := unit.DaemonSource(akar, u.PathManifest, u.Slug)
	runtime := filepath.Join(akar, "storage", "daemons", u.Slug)

	if err := os.MkdirAll(runtime, 0o755); err != nil {
		return Result{}, fmt.Errorf("siapkan runtime dir: %w", err)
	}

	// A unit with no build steps needs no source folder at all, and demanding one would
	// reject a whole legitimate class of units: dropins in units.d/ run commands already
	// installed on the machine (php artisan queue:work, reverb) and have no daemons/{slug}/
	// to build. Checked first because the source check below exists to give a clear error
	// for a build that WILL actually run — not as a precondition for running a process.
	if len(u.Build) == 0 {
		return Result{Dijalankan: false, Alasan: "tak ada langkah build"}, nil
	}

	if st, err := os.Stat(source); err != nil || !st.IsDir() {
		return Result{}, fmt.Errorf("source daemon tak ditemukan: %s", source)
	}

	if !paksa && u.Ready != "" {
		if _, err := os.Stat(u.Ready); err == nil {
			return Result{Dijalankan: false, Alasan: "artefak sudah ada: " + u.Ready}, nil
		}
	}

	for _, c := range u.Build {
		cctx, batal := context.WithTimeout(ctx, PerCommandTimeout)
		argv := shellCommand(c)
		cmd := exec.CommandContext(cctx, argv[0], argv[1:]...)
		cmd.Dir = source
		cmd.Env = append(os.Environ(), "PATH="+unit.BuildPath())
		out, err := cmd.CombinedOutput()
		batal()
		if err != nil {
			return Result{Dijalankan: true}, fmt.Errorf("build %s failed pada %q:\n%s", u.Slug, c, strings.TrimSpace(string(out)))
		}
	}

	return Result{Dijalankan: true}, nil
}
