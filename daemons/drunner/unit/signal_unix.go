//go:build unix

package unit

import (
	"strings"
	"syscall"
)

// SIGUSR1/2 exist only on POSIX; Windows has no analogue, so they are rejected there.
func platformSignal(s string) (syscall.Signal, bool) {
	switch strings.ToUpper(strings.TrimPrefix(strings.ToUpper(s), "SIG")) {
	case "USR1":
		return syscall.SIGUSR1, true
	case "USR2":
		return syscall.SIGUSR2, true
	}
	return 0, false
}
