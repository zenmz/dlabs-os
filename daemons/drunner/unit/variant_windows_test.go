//go:build windows

package unit

import "testing"

const manifestVariant = `{"slug":"x","daemon":{
	"name":"xd",
	"program":["{RUNTIME}/xd","-mount","/"],
	"ready":"{RUNTIME}/xd",
	"windows":{"name":"BUKAN-INI","program":["{RUNTIME}/xd.exe","-mount","C:\\"],"ready":"{RUNTIME}/xd.exe"}}}`

// The "windows" block overrides per field; anything it omits keeps the POSIX default. If this
// stops working the daemon starts with POSIX argv on Windows and fails for a reason that points
// at the daemon rather than at the manifest.
func TestWindowsVariantOverridesPerField(t *testing.T) {
	u := satuUnit(t, manifestVariant)
	if u.Rusak != "" {
		t.Fatalf("unit rusak: %s", u.Rusak)
	}
	if got := u.Program[len(u.Program)-1]; got != `C:\` {
		t.Errorf("argumen -mount = %q, mau %q", got, `C:\`)
	}
	if got := u.Program[0]; !hasSuffix(got, "xd.exe") {
		t.Errorf("program[0] = %q, mau berakhiran xd.exe", got)
	}
}

// Unit identity must not be overridable: a slug differing per OS splits one package into two
// units, and the collision only surfaces on one platform.
func TestWindowsVariantLeavesIdentityAlone(t *testing.T) {
	u := satuUnit(t, manifestVariant)
	if u.Nama != "xd" {
		t.Errorf("nama = %q, mau tetap %q", u.Nama, "xd")
	}
	if u.Slug != "x" {
		t.Errorf("slug = %q, mau tetap %q", u.Slug, "x")
	}
}

func hasSuffix(s, akhir string) bool {
	return len(s) >= len(akhir) && s[len(s)-len(akhir):] == akhir
}
