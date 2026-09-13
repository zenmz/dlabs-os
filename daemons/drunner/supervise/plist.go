package supervise

import (
	"os"
	"path/filepath"

	"drunnerd/unit"
)

// PrefixLabel is the launchd label prefix used by the PHP DaemonManager.
const PrefixLabel = "com.dlabs.server-test.daemon."

// LaunchAgentsDir can be overridden (flag --launch-agents-dir) so the proof scripts can
// exercise the "do not run what launchd still holds" rule without touching this machine's
// ~/Library/LaunchAgents — that folder holds plists for genuinely live daemons, and a test
// that touches them could kill them.
var LaunchAgentsDir = filepath.Join(unit.Home(), "Library/LaunchAgents")

func PlistPath(slug string) string {
	return filepath.Join(LaunchAgentsDir, PrefixLabel+slug+".plist")
}

// PlistExists answers the question that actually matters: is there ANOTHER PARTY entitled
// to run this unit?
//
// It serves as an automatic gate instead of a hand-maintained managed list. The reason: the
// plist file IS the hazard — it is what launchd reads at login and on `bootstrap`, and for
// as long as it exists, running the same unit here means two processes fighting over one
// port. Recording that in a separate list would demand the list never drift from the state
// of the files, and such drift raises no error at all — only doubled daemons.
//
// A deliberate consequence: this gate LIQUIDATES ITSELF. Once `ambil-alih` removes the last
// plist there is nothing left to mark, and a package installed after that runs as soon as
// its manifest is read. On a machine without launchd (Linux, Docker) it never holds
// anything back.
func PlistExists(slug string) bool {
	st, err := os.Stat(PlistPath(slug))
	return err == nil && !st.IsDir()
}
