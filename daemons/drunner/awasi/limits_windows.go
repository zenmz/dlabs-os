//go:build windows

package awasi

// Windows has no per-process descriptor limit to raise: handles are bounded by the
// system-wide handle table, not by a POSIX-style RLIMIT the runner could lift.
const FileLimitApplies = false

// BatasBerkasDiinginkan is kept so callers compile; it carries no meaning here.
const BatasBerkasDiinginkan uint64 = 0

func NaikkanBatasBerkas() (lama, baru uint64, err error) {
	return 0, 0, nil
}
