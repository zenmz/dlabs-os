//go:build windows

package bangun

import "os"

// cmd.exe is the Windows counterpart of /bin/sh here; /C keeps the same "run one command
// line, honouring its quoting" contract the manifests were written against.
func shellCommand(c string) []string {
	comspec := os.Getenv("COMSPEC")
	if comspec == "" {
		comspec = "cmd.exe"
	}
	return []string{comspec, "/C", c}
}
