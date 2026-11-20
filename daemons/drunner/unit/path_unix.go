//go:build unix

package unit

import (
	"os"
	"strconv"
)

// Mirrors the fixed Homebrew/Go prefixes in DaemonManager::buildPath().
func platformToolchainPath() []string {
	return []string{
		"/opt/homebrew/bin",
		"/opt/homebrew/opt/php@8.5/bin",
		"/usr/local/go/bin",
	}
}

func fallbackPath() string {
	return "/usr/bin:/bin:/usr/sbin:/sbin"
}

// RuntimePath mirrors DaemonManager::runtimePath() — constant, no node/cargo/go.
// A manifest `env.PATH` may override it, same as in the plist.
const RuntimePath = "/opt/homebrew/bin:/opt/homebrew/opt/php@8.5/bin:/usr/bin:/bin:/usr/sbin:/sbin"

func uidToken() string {
	return strconv.Itoa(os.Getuid())
}
