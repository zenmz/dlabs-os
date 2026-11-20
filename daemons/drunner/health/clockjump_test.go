// The tests here read no clock and touch no filesystem — that is precisely why the health
// decision was split out into pure functions in clockjump.go. Its runtime behaviour (that
// the runner really does NOT kill a unit that recovers before the threshold, and really
// does forgive a probe whose gap jumped) is proven by fixture/sehat-proof.sh and
// fixture/lompat-proof.sh.
package health

import (
	"testing"
	"time"
)

const (
	interval = 15 * time.Second
	tenggat  = 5 * time.Second
)

func TestJumped(t *testing.T) {
	kasus := []struct {
		nama string
		j    Delay
		mau  bool
	}{
		{"normal cadence", Delay{AntarProbe: 15 * time.Second, LamaProbe: time.Millisecond}, false},
		{"slight jitter above the interval", Delay{AntarProbe: 18 * time.Second, LamaProbe: time.Millisecond}, false},
		{"exactly at the limit is not yet a jump", Delay{AntarProbe: 35 * time.Second, LamaProbe: time.Millisecond}, false},
		{"slept overnight", Delay{AntarProbe: 32652 * time.Second, LamaProbe: 3 * time.Second}, true},
		{"frozen in the middle of a probe", Delay{AntarProbe: 15 * time.Second, LamaProbe: 9 * time.Hour}, true},
		{"wall clock went back", Delay{AntarProbe: -5 * time.Minute, LamaProbe: time.Millisecond}, true},
		{"first probe has nothing to compare with", Delay{AntarProbe: 0, LamaProbe: time.Millisecond}, false},
	}
	for _, k := range kasus {
		t.Run(k.nama, func(t *testing.T) {
			got, sebab := Jumped(k.j, interval, tenggat)
			if got != k.mau {
				t.Fatalf("Jumped(%+v) = %v, want %v", k.j, got, k.mau)
			}
			if got && sebab == "" {
				t.Fatal("jump without reason — the figures would never reach the log")
			}
		})
	}
}

// The 2-second tolerance floor exists so units with very short intervals do not mistake
// ordinary scheduler jitter for a clock jump — were that to happen, REAL failures would be
// forgiven too and the health check would quietly stop applying.
func TestJumpedToleranceFloor(t *testing.T) {
	j := Delay{AntarProbe: 3 * time.Second, LamaProbe: time.Millisecond}
	if lompat, _ := Jumped(j, time.Second, time.Second); lompat {
		t.Fatal("a 3s gap at a 1s interval counted as a jump — the 2s tolerance floor was not applied")
	}
	j.AntarProbe = 5 * time.Second
	if lompat, _ := Jumped(j, time.Second, time.Second); !lompat {
		t.Fatal("a 5s gap at a 1s interval (limit 4s) should be a jump")
	}
}

func normalized() Delay { return Delay{AntarProbe: interval, LamaProbe: time.Millisecond} }

func TestScorerAccumulatesToThreshold(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}

	for i, mau := range []Action{AksiBelumCukup, AksiBelumCukup, AksiTindak} {
		aksi, n, _ := p.Value(true, normalized())
		if aksi != mau {
			t.Fatalf("failure #%d: action %v, want %v", i+1, aksi, mau)
		}
		if n != i+1 {
			t.Fatalf("failure #%d: streak %d, want %d", i+1, n, i+1)
		}
	}
}

// The test that separates "consecutive" from "cumulative". An implementation that counts
// cumulatively passes every other test in this file — and in production it still kills
// healthy daemons, just more slowly.
func TestScorerSuccessResetsStreak(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}

	p.Value(true, normalized())
	p.Value(true, normalized())
	if aksi, _, _ := p.Value(false, normalized()); aksi != AksiSehat {
		t.Fatalf("a successful probe should be AksiSehat, got %v", aksi)
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Value(true, normalized()); aksi == AksiTindak {
			t.Fatalf("acted on failure #%d after the streak was reset — the counter is cumulative, not consecutive", i+1)
		}
	}
}

func TestScorerJumpResetsStreak(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}
	lompat := Delay{AntarProbe: 9 * time.Hour, LamaProbe: 3 * time.Second}

	p.Value(true, normalized())
	aksi, _, sebab := p.Value(true, lompat)
	if aksi != AksiAbaikan {
		t.Fatalf("failure after a jump: action %v, want AksiAbaikan", aksi)
	}
	if sebab == "" {
		t.Fatal("forgiveness without reason — nothing to check it against in the log")
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Value(true, normalized()); aksi == AksiTindak {
			t.Fatalf("acted on failure #%d after a jump reset the streak", i+1)
		}
	}
}

// A clock jump can invent a failure; it cannot invent a success. Discarding a SUCCESSFUL
// probe only delays recognising a unit that is healthy.
func TestScorerSuccessDuringJumpStillCounts(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}
	if aksi, _, _ := p.Value(false, Delay{AntarProbe: 9 * time.Hour}); aksi != AksiSehat {
		t.Fatalf("successful probe across a jump: action %v, want AksiSehat", aksi)
	}
}

// Pins the FAILURE DIRECTION: a threshold left unset behaves like the old version (acting
// on a single failure) rather than like a health check that is dead.
func TestScorerZeroThresholdMeansOne(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat}
	if aksi, _, _ := p.Value(true, normalized()); aksi != AksiTindak {
		t.Fatalf("threshold 0: action %v, want AksiTindak (behaves like 1)", aksi)
	}
}
