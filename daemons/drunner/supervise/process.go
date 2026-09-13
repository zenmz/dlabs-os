package supervise

import (
	"crypto/sha256"
	"encoding/hex"
	"strings"
	"time"
)

// StartTime turns `ps -o lstart=` output into a time.
//
// Used when adopting: without it an adopted unit's uptime counts from when it was ADOPTED
// rather than from when the process started — and that number lies at exactly the moment
// someone most needs to read it ("how long has this daemon been up undisturbed?"). When the
// format cannot be read the caller falls back to now: an uptime that is too small is more
// honest than an invented one.
func StartTime(lstart string) (time.Time, bool) {
	for _, format := range []string{"Mon Jan _2 15:04:05 2006", "Mon Jan 2 15:04:05 2006"} {
		if t, err := time.ParseInLocation(format, strings.TrimSpace(lstart), time.Local); err == nil {
			return t, true
		}
	}
	return time.Time{}, false
}

func ArgvFingerprint(perintah string) string {
	h := sha256.Sum256([]byte(perintah))
	return hex.EncodeToString(h[:])[:16]
}

// IsOurs answers whether the recorded PID really is the process we once started.
//
// Three things are checked and all three are needed: the PID alone is not enough because
// the system recycles PID numbers, and another process that happens to inherit that number
// would be adopted and then killed by us. Start time separates the recycling; the command
// line separates processes that happen to be born in the same second.
func IsOurs(pid int, mulaiTercatat, argvTercatat string) bool {
	if !Alive(pid) {
		return false
	}
	mulai, perintah, err := ProcessInfo(pid)
	if err != nil {
		return false
	}
	return mulai == mulaiTercatat && ArgvFingerprint(perintah) == argvTercatat
}
