//go:build unix

package supervise

import (
	"os"
	"os/exec"
	"strconv"
	"strings"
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

const childLimitHelperEnv = "DRUNNER_CHILD_LIMIT_HELPER"

// Runs inside the re-executed test binary: raise the limit, then report what a child sees.
func TestChildLimitHelper(t *testing.T) {
	if os.Getenv(childLimitHelperEnv) != "1" {
		t.Skip("helper for TestRaiseFileLimitReachesChildren")
	}
	if _, _, err := RaiseFileLimit(); err != nil {
		t.Fatalf("RaiseFileLimit: %v", err)
	}
	out, err := exec.Command("/bin/sh", "-c", "ulimit -n").Output()
	if err != nil {
		t.Fatalf("child: %v", err)
	}
	os.Stdout.WriteString("CHILD_LIMIT=" + strings.TrimSpace(string(out)) + "\n")
}

// Children inherit the raised limit, not the one the runner started with.
//
// The Go runtime raises its own soft limit at startup and puts the ORIGINAL back in every
// child it spawns unless the program calls Setrlimit itself. Under launchd (start limit 256)
// the runner therefore read 10240, skipped Setrlimit as "already enough", and every daemon
// still ran with 256 — p2pd died of EMFILE on startup. The runner's own limit looked right
// throughout, so only a child can show the defect; the binary is re-executed under 256 to
// start the way launchd starts it.
func TestRaiseFileLimitReachesChildren(t *testing.T) {
	if os.Getenv(childLimitHelperEnv) == "1" {
		t.Skip("running as helper")
	}
	asli := readLimit(t)
	if asli.Max < DesiredFileLimit {
		t.Skip("the hard limit leaves no room to raise")
	}

	// -S: launchd lowers only the soft limit; a bare `ulimit -n` would lower the hard one too and leave nothing to raise.
	cmd := exec.Command("/bin/sh", "-c", `ulimit -Sn 256 && exec "$0" -test.run='^TestChildLimitHelper$' -test.count=1 -test.v`, os.Args[0])
	cmd.Env = append(os.Environ(), childLimitHelperEnv+"=1")
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("helper failed: %v\n%s", err, out)
	}

	var got string
	for _, line := range strings.Split(string(out), "\n") {
		if v, ok := strings.CutPrefix(line, "CHILD_LIMIT="); ok {
			got = v
		}
	}
	limit, err := strconv.ParseUint(got, 10, 64)
	if err != nil {
		t.Fatalf("no child limit in helper output:\n%s", out)
	}
	if limit < DesiredFileLimit {
		t.Fatalf("child started with limit %d, want at least %d (the runner's start limit leaked back)", limit, DesiredFileLimit)
	}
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
