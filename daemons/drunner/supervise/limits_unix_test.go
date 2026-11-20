//go:build unix

package supervise

import (
	"syscall"
	"testing"
)

func readLimit(t *testing.T) syscall.Rlimit {
	t.Helper()
	var r syscall.Rlimit
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		t.Fatalf("getrlimit: %v", err)
	}
	return r
}

// A low soft limit REALLY does get raised.
//
// The starting value is first lowered to 256 — exactly what launchd hands out — so this test
// cannot pass on a machine whose limit already happens to be high. Without that lowering,
// `RaiseFileLimit` takes the "already enough" branch and not one of its meaningful lines
// runs.
func TestRaiseFileLimitRaisesALowOne(t *testing.T) {
	asli := readLimit(t)
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	rendah := asli
	rendah.Cur = 256
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &rendah); err != nil {
		t.Skipf("cannot lower the limit to set up the test: %v", err)
	}

	lama, baru, err := RaiseFileLimit()
	if err != nil {
		t.Fatalf("RaiseFileLimit: %v", err)
	}
	if lama != 256 {
		t.Fatalf("old limit reported as %d, should be 256", lama)
	}

	diharap := DesiredFileLimit
	if asli.Max < diharap {
		diharap = asli.Max
	}
	if baru != diharap {
		t.Fatalf("new limit %d, should be %d", baru, diharap)
	}

	// What comes back has to be the number IN FORCE, not the number requested.
	if berlaku := readLimit(t); berlaku.Cur != baru {
		t.Fatalf("reported %d but effective %d", baru, berlaku.Cur)
	}
}

// The control case: a limit that is already high enough is NOT lowered.
//
// Without this test an implementation that always writes `DesiredFileLimit` passes the test
// above too — and on a machine whose limit was deliberately set higher, it quietly trims it.
func TestRaiseFileLimitDoesNotLowerAHighOne(t *testing.T) {
	asli := readLimit(t)
	if asli.Max <= DesiredFileLimit {
		t.Skip("the hard limit leaves no room above the wanted value")
	}
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	tinggi := asli
	tinggi.Cur = DesiredFileLimit + 1024
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &tinggi); err != nil {
		t.Skipf("cannot raise the limit to set up the test: %v", err)
	}

	lama, baru, err := RaiseFileLimit()
	if err != nil {
		t.Fatalf("RaiseFileLimit: %v", err)
	}
	if lama != tinggi.Cur || baru != tinggi.Cur {
		t.Fatalf("limit %d changed to %d — one that is already enough must not be touched", lama, baru)
	}
}

// The request never exceeds the HARD limit.
//
// Setrlimit rejects the whole call when Cur exceeds Max, so an implementation that does not
// clamp to Max fails to raise anything at all on a machine with a low hard limit — and it
// fails as an error, not as a partially raised limit.
func TestRaiseFileLimitClampsToHardLimit(t *testing.T) {
	asli := readLimit(t)
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	sempit := asli
	sempit.Cur = 256
	sempit.Max = 512
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &sempit); err != nil {
		t.Skipf("cannot narrow the hard limit: %v", err)
	}

	lama, baru, err := RaiseFileLimit()
	if err != nil {
		t.Fatalf("RaiseFileLimit: %v", err)
	}
	if lama != 256 || baru != 512 {
		t.Fatalf("from %d to %d, should be 256 to 512 (hard limit)", lama, baru)
	}
}
