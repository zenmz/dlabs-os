//go:build unix

package supervise

import (
	"fmt"
	"syscall"
)

// DesiredFileLimit is the number of file descriptors the runner asks for itself, and
// therefore for every one of its children.
//
// The number is not a loose guess: `kern.maxfilesperproc` on macOS is 10240, so asking for
// more only earns a refusal. What matters is not the exact value but that it sits far
// above 256.
const DesiredFileLimit uint64 = 10240

// FileLimitApplies marks whether this platform has a per-process descriptor limit at all.
const FileLimitApplies = true

// RaiseFileLimit raises the runner's RLIMIT_NOFILE and returns the soft limit before and
// after. Children inherit it at fork.
//
// It exists because p2pd died over and over on startup with EMFILE under the runner: launchd
// starts the runner with a soft limit of 256, and p2pd's startup burst (contact-sync to every
// peer at once) needs more. Run by hand under `ulimit -n 256` it died the same way; under
// 4096 it lived.
//
// Setrlimit is called EVEN WHEN the limit already looks high enough. The Go runtime raises its
// own soft limit at startup and restores the original in every child it spawns, unless the
// program calls Setrlimit itself. Skipping the call made the runner read 10240 and log
// "10240 -> 10240" while every daemon still started with 256.
func RaiseFileLimit() (lama, baru uint64, err error) {
	var r syscall.Rlimit
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return 0, 0, fmt.Errorf("read RLIMIT_NOFILE: %w", err)
	}
	lama = r.Cur

	target := DesiredFileLimit
	// A lower hard limit wins. Asking above it makes Setrlimit fail outright, so a soft
	// limit that could genuinely have been raised ends up not raised at all.
	if r.Max < target {
		target = r.Max
	}
	if lama < target {
		r.Cur = target
	}

	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("set RLIMIT_NOFILE to %d: %w", r.Cur, err)
	}

	// Read BACK, not assumed from the value just written: the kernel may grant less than
	// asked, and the number reported has to be the number in force.
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("re-read RLIMIT_NOFILE: %w", err)
	}
	return lama, r.Cur, nil
}
