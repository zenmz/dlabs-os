// Package unit models one thing the runner runs, and turns a manifest block into that
// model.
//
// STATED LIMIT: this package reads no filesystem beyond substituting tokens into absolute
// paths. It does not check whether the program it names actually exists, runs nothing, and
// has no idea whether a unit is alive.
package unit

import (
	"drunnerd/schedule"

	"fmt"
	"syscall"
	"time"
)

// Origin states where a unit was found. Used for reporting; NOT used to decide any
// behaviour — the PHP DaemonManager never reads `kind` either, and "core cannot be
// uninstalled" there is an emergent property of where the globs point, not a coded rule.
type Origin string

const (
	AsalCore    Origin = "core"    // daemons/*/manifest.json
	AsalPlugin  Origin = "plugin"  // plugins/*/manifest.json
	AsalWidget  Origin = "widget"  // widgets/*/manifest.json
	AsalRepo    Origin = "repo"    // daemons/drunner/units.d/*.json
	AsalRuntime Origin = "runtime" // storage/daemons/drunner/units.d/*.json
)

type Kind string

const (
	TipeService Kind = "service"
	TipeOneshot Kind = "oneshot" // run on a schedule rather than supervised continuously
)

type Restart string

const (
	RestartSelalu    Restart = "always"
	RestartSaatGagal Restart = "on-failure"
	RestartTidak     Restart = "never"
)

type Backoff struct {
	Min    time.Duration
	Max    time.Duration
	Faktor float64
}

// Delay returns how long to wait before attempt n (n starts at 0 for the first restart).
// Split out as a pure function so it can be tested — arithmetic living inside a supervisor
// loop can never be proven on its own.
func (b Backoff) Delay(percobaan int) time.Duration {
	if percobaan < 0 {
		percobaan = 0
	}
	d := float64(b.Min)
	for i := 0; i < percobaan; i++ {
		d *= b.Faktor
		if d >= float64(b.Max) {
			return b.Max
		}
	}
	if d >= float64(b.Max) {
		return b.Max
	}
	return time.Duration(d)
}

type CrashLoop struct {
	Restart int           // how many restarts
	Jendela time.Duration // within how long
}

type HealthKind string

const (
	SehatHTTP HealthKind = "http"
	SehatTCP  HealthKind = "tcp"
	SehatUnix HealthKind = "unix"
	SehatExec HealthKind = "exec"
)

type OnFailure string

const (
	GagalRestart OnFailure = "restart"
	GagalLapor   OnFailure = "report"
)

type Health struct {
	Jenis     HealthKind
	URL       string   // http
	Alamat    string   // tcp host:port / unix path
	Perintah  []string // exec
	Interval  time.Duration
	Tenggat   time.Duration
	Tenggang  time.Duration // grace: failures are ignored this long after the process starts
	OnFailure OnFailure
	Ambang    int // how many CONSECUTIVE failures before acting
}

type Log struct {
	UkuranMaks int64 // bytes
	Simpan     int   // how many rotated files are kept
}

// Unit is one thing the runner runs. Its fields already have their tokens substituted and
// their defaults applied — a reader need not know the manifest's shape.
type Unit struct {
	Slug         string
	Origin       Origin
	PathManifest string

	Nama    string // daemon.name — informational only; the slug does NOT come from here
	Runtime string // go/rust/python — informational only

	Build   []string
	Ready   string
	Program []string
	Cwd     string
	Env     map[string]string

	// Port and Socket are DECLARATIONS, not bindings: the runner opens neither and forces
	// no unit to use them. They serve two purposes — `doctor` checks collisions against
	// declared numbers instead of guessing them from argv, and both are available as the
	// {PORT}/{SOCKET} tokens so one value can be reused across program, env and health
	// without being written out repeatedly.
	//
	// Both sit outside Fingerprint(): changing them without using them in argv changes no
	// process, so there is nothing to restart.
	Port   int
	Socket string

	Kind        Kind
	Aktif       bool
	Restart     Restart
	Backoff     Backoff
	CrashLoop   CrashLoop
	Butuh       []string
	SinyalStop  syscall.Signal
	TenggatStop time.Duration
	Health      *Health
	Log         Log

	// Schedule is filled only for TipeOneshot, and conversely: a oneshot unit without a
	// schedule is rejected. It sits outside Fingerprint() — changing a schedule changes no
	// process, so nothing needs rerunning because of it.
	Schedule *schedule.Schedule

	// Broken holds the reason a unit is unfit to run. A broken unit STAYS in the list and
	// stays reported — it never vanishes quietly, because a unit missing from the list
	// cannot be told apart from a unit that never existed.
	Broken string
}

func (u Unit) Valid() bool { return u.Broken == "" }

func (u Unit) String() string {
	if u.Broken != "" {
		return fmt.Sprintf("%s (broken: %s)", u.Slug, u.Broken)
	}
	return u.Slug
}
