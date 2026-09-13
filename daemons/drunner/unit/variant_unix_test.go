//go:build unix

package unit

import "testing"

// On POSIX the "windows" block must have NO effect at all — if it leaks through, the macOS
// production machine runs argv written for Windows.
func TestWindowsVariantIgnoredOnPosix(t *testing.T) {
	u := satuUnit(t, `{"slug":"x","daemon":{
		"program":["{RUNTIME}/xd","-mount","/"],
		"windows":{"program":["{RUNTIME}/xd.exe","-mount","C:\\"]}}}`)
	if u.Rusak != "" {
		t.Fatalf("unit rusak: %s", u.Rusak)
	}
	if got := u.Program[len(u.Program)-1]; got != "/" {
		t.Errorf("argumen -mount = %q, mau %q", got, "/")
	}
}
