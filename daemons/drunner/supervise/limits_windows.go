//go:build windows

package supervise

// Windows has no per-process descriptor limit to raise: handles are bounded by the
// system-wide handle table, not by a POSIX-style RLIMIT the runner could lift.
const FileLimitApplies = false

// DesiredFileLimit is kept so callers compile; it carries no meaning here.
const DesiredFileLimit uint64 = 0

func RaiseFileLimit() (lama, baru uint64, err error) {
	return 0, 0, nil
}
