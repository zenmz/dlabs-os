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
// after.
//
// It was born from p2pd dying over and over on restart with errno 24 — EMFILE, a PER
// PROCESS limit, not a machine-wide quota. The runner gave up with the verdict `crashloop`,
// one word that points at the daemon's code and not at the descriptor budget holding it.
//
// What was proven: that same p2pd, run by hand, died under `ulimit -n 256` with that error
// and lived under 10240 — at rest it uses ~190 descriptors, so what killed it was the spike
// on startup (contact-sync to every peer at once), and even 190 sits far too close to 256.
//
// What was NOT proven, and therefore must not be written down as the cause: where that 256
// came from. Ever since, the runner has always started with a soft limit of 10240 — via
// `kickstart` as well as `bootout`+`bootstrap` — so this function is a no-op on this
// machine, and the condition that killed p2pd cannot be reproduced. `launchctl limit
// maxfiles` reports 256, but that is plainly not what applies.
//
// The value of this function therefore rests on two things that hold whatever the cause: it
// lifts the ceiling on a machine that really does hand out a narrow budget, and it PRINTS
// the ceiling in force. A limit nobody ever states cannot be told apart from a limit that
// merely happened to suffice — and that is what made the first incident spend its time on
// the wrong suspect.
func RaiseFileLimit() (lama, baru uint64, err error) {
	var r syscall.Rlimit
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return 0, 0, fmt.Errorf("baca RLIMIT_NOFILE: %w", err)
	}
	lama = r.Cur

	target := DesiredFileLimit
	// A lower hard limit wins. Asking above it makes Setrlimit fail outright, so a soft
	// limit that could genuinely have been raised ends up not raised at all.
	if r.Max < target {
		target = r.Max
	}
	if lama >= target {
		return lama, lama, nil
	}

	r.Cur = target
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("naikkan RLIMIT_NOFILE ke %d: %w", target, err)
	}

	// Read BACK, not assumed from the value just written: the kernel may grant less than
	// asked, and the number reported has to be the number in force.
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("baca ulang RLIMIT_NOFILE: %w", err)
	}
	return lama, r.Cur, nil
}
