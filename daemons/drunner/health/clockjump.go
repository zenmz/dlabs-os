package health

import (
	"fmt"
	"time"
)

// WHY THIS FILE IS SEPARATE FROM watcher.go. Every "does this unit deserve to be killed"
// decision lives here as pure functions — no clock, no processes, no files — so it can be
// exercised by `go test`. What is left in `supervise.watchHealth` is only reading the clock
// and wiring things together; the part that has no tests is kept as thin as possible.
//
// THE HISTORY THAT PRODUCED IT: before this, a single failed probe killed a unit outright.
// `metrics` — the only unit the runner held — was restarted 23 times in 24 hours, all of
// them blamed on "context deadline exceeded" against an endpoint answering in 0.5 ms. The
// gap between restarts was as long as the machine had slept overnight.

// Delay is TWO WALL-CLOCK measurements (time.Now().Round(0) — the monotonic reading is
// stripped at both ends). Wall clock is used because it is the only one that keeps moving
// while the process itself is frozen.
type Delay struct {
	AntarProbe time.Duration // start of previous probe -> start of this one; 0 = nothing to compare
	LamaProbe  time.Duration // start -> end of this probe
}

// Jumped answers: is this measured gap impossible for a normally running process to
// produce?
//
// DELIBERATELY NOT USED: divergence between the wall clock and the monotonic clock. Under
// `kill -STOP` both clocks advance together (zero difference); under macOS sleep
// mach_absolute_time stops while the wall clock keeps running. A predicate resting on
// divergence therefore cannot be proven by any script on this machine — it would go red over
// correct code, and the next temptation would be to weaken the script. The predicate
// "wall-clock gap far exceeds the schedule" fires in BOTH cases.
func Jumped(j Delay, interval, tenggat time.Duration) (bool, string) {
	toleransi := interval
	if toleransi < 2*time.Second {
		toleransi = 2 * time.Second
	}

	if batas := interval + tenggat + toleransi; j.AntarProbe > batas {
		return true, fmt.Sprintf("jarak antar-probe %s (jadwal %s, batas %s)",
			rounded(j.AntarProbe), rounded(interval), rounded(batas))
	}
	// Frozen MID-REQUEST: the gap looks normal but the probe itself is hours old. This is
	// the shape that best matches the production error "context deadline exceeded" — the
	// deadline blew precisely because the machine stood still.
	if batas := tenggat + toleransi; j.LamaProbe > batas {
		return true, fmt.Sprintf("satu probe berlangsung %s (tenggat %s, batas %s)",
			rounded(j.LamaProbe), rounded(tenggat), rounded(batas))
	}
	// The wall clock moved backwards (an NTP correction on wake). Indistinguishable from a
	// freeze, and the safe response is the same.
	if j.AntarProbe < -toleransi {
		return true, fmt.Sprintf("jam dinding mundur %s", rounded(-j.AntarProbe))
	}
	return false, ""
}

type Action int

const (
	AksiSehat      Action = iota // the probe succeeded
	AksiBelumCukup               // failed, but has not reached the threshold
	AksiTindak                   // failed consecutively up to the threshold
	AksiAbaikan                  // the result is not valid: process or machine had just frozen
)

// Scorer holds the length of the consecutive failure streak. One scorer per process run; it
// dies together with its health goroutine.
type Scorer struct {
	Interval time.Duration
	Tenggat  time.Duration
	Ambang   int

	berturut int
}

// Value returns the action, the streak length after this probe, and a human-readable reason
// (empty when there is nothing to explain).
//
// The order of its three branches is part of the contract:
//
//  1. A success is never discarded, not even when its gap jumped. A clock jump can invent a
//     FAILURE; it cannot invent a success.
//  2. A failure whose gap jumped is discarded and the streak is reset to zero.
//  3. Everything else accumulates towards the threshold.
func (p *Scorer) Value(failed bool, j Delay) (Action, int, string) {
	if !failed {
		p.berturut = 0
		return AksiSehat, 0, ""
	}

	if lompat, sebab := Jumped(j, p.Interval, p.Tenggat); lompat {
		p.berturut = 0
		return AksiAbaikan, 0, sebab
	}

	p.berturut++
	// A threshold < 1 is treated as 1: it fails towards the old behaviour (acting on a
	// single failure) rather than towards "never acts". What keeps a zero from ever reaching
	// here is the default in unit.readHealth — and that is pinned by a test, because an
	// oversight there would resurrect the old bug without a single error.
	ambang := p.Ambang
	if ambang < 1 {
		ambang = 1
	}
	if p.berturut >= ambang {
		return AksiTindak, p.berturut, ""
	}
	return AksiBelumCukup, p.berturut, ""
}

func rounded(d time.Duration) time.Duration { return d.Round(time.Millisecond) }
