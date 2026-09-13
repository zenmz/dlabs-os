//go:build unix

package bangun

// Build steps go through a shell because manifests carry quoting like -ldflags="-s -w".
func shellCommand(c string) []string {
	return []string{"/bin/sh", "-c", c}
}
