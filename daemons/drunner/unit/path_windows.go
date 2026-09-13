//go:build windows

package unit

import (
	"os"
	"path/filepath"
)

// Windows has no fixed toolchain prefix the way Homebrew does; installers put themselves on PATH.
func platformToolchainPath() []string {
	var dir []string
	if pf := os.Getenv("ProgramFiles"); pf != "" {
		kandidat := filepath.Join(pf, "Go", "bin")
		if st, err := os.Stat(kandidat); err == nil && st.IsDir() {
			dir = append(dir, kandidat)
		}
	}
	return dir
}

func fallbackPath() string {
	akar := os.Getenv("SystemRoot")
	if akar == "" {
		akar = `C:\Windows`
	}
	return filepath.Join(akar, "system32") + string(os.PathListSeparator) + akar
}

// RuntimePath has no plist counterpart on Windows, so it inherits the runner's own PATH
// rather than pinning prefixes that do not exist here.
var RuntimePath = runtimePath()

func runtimePath() string {
	if p := os.Getenv("PATH"); p != "" {
		return p
	}
	return fallbackPath()
}

// Windows has no POSIX uid; DaemonManager::uid() returns 0 here too, so both readers agree.
func uidToken() string {
	return "0"
}
