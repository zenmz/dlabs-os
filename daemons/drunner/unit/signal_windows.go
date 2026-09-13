//go:build windows

package unit

import "syscall"

// Windows has no SIGUSR1/2 — a unit declaring one is rejected at parse, not silently ignored.
func platformSignal(string) (syscall.Signal, bool) {
	return 0, false
}
