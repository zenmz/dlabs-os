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
		{"irama normalized", Delay{AntarProbe: 15 * time.Second, LamaProbe: time.Millisecond}, false},
		{"jitter sedikit di atas interval", Delay{AntarProbe: 18 * time.Second, LamaProbe: time.Millisecond}, false},
		{"tepat di batas belum lompat", Delay{AntarProbe: 35 * time.Second, LamaProbe: time.Millisecond}, false},
		{"tidur semalam", Delay{AntarProbe: 32652 * time.Second, LamaProbe: 3 * time.Second}, true},
		{"beku di tengah probe", Delay{AntarProbe: 15 * time.Second, LamaProbe: 9 * time.Hour}, true},
		{"jam dinding mundur", Delay{AntarProbe: -5 * time.Minute, LamaProbe: time.Millisecond}, true},
		{"probe pertama tak punya pembanding", Delay{AntarProbe: 0, LamaProbe: time.Millisecond}, false},
	}
	for _, k := range kasus {
		t.Run(k.nama, func(t *testing.T) {
			got, sebab := Jumped(k.j, interval, tenggat)
			if got != k.mau {
				t.Fatalf("Jumped(%+v) = %v, mau %v", k.j, got, k.mau)
			}
			if got && sebab == "" {
				t.Fatal("lompatan tanpa alasan — angkanya tak akan pernah sampai ke log")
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
		t.Fatal("jarak 3s pada interval 1s dianggap lompatan — lantai toleransi 2s tak berlaku")
	}
	j.AntarProbe = 5 * time.Second
	if lompat, _ := Jumped(j, time.Second, time.Second); !lompat {
		t.Fatal("jarak 5s pada interval 1s (batas 4s) seharusnya lompatan")
	}
}

func normalized() Delay { return Delay{AntarProbe: interval, LamaProbe: time.Millisecond} }

func TestScorerAccumulatesToThreshold(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}

	for i, mau := range []Action{AksiBelumCukup, AksiBelumCukup, AksiTindak} {
		aksi, n, _ := p.Value(true, normalized())
		if aksi != mau {
			t.Fatalf("kegagalan ke-%d: aksi %v, mau %v", i+1, aksi, mau)
		}
		if n != i+1 {
			t.Fatalf("kegagalan ke-%d: rentetan %d, mau %d", i+1, n, i+1)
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
		t.Fatalf("probe berhasil mestinya AksiSehat, dapat %v", aksi)
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Value(true, normalized()); aksi == AksiTindak {
			t.Fatalf("bertindak pada kegagalan ke-%d sesudah rentetan dinolkan — penghitungnya kumulatif, bukan berturut-turut", i+1)
		}
	}
}

func TestScorerJumpResetsStreak(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}
	lompat := Delay{AntarProbe: 9 * time.Hour, LamaProbe: 3 * time.Second}

	p.Value(true, normalized())
	aksi, _, sebab := p.Value(true, lompat)
	if aksi != AksiAbaikan {
		t.Fatalf("kegagalan sesudah lompatan: aksi %v, mau AksiAbaikan", aksi)
	}
	if sebab == "" {
		t.Fatal("pengampunan tanpa alasan — tak ada yang bisa memeriksanya di log")
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Value(true, normalized()); aksi == AksiTindak {
			t.Fatalf("bertindak pada kegagalan ke-%d sesudah lompatan menolkan rentetan", i+1)
		}
	}
}

// A clock jump can invent a failure; it cannot invent a success. Discarding a SUCCESSFUL
// probe only delays recognising a unit that is healthy.
func TestScorerSuccessDuringJumpStillCounts(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}
	if aksi, _, _ := p.Value(false, Delay{AntarProbe: 9 * time.Hour}); aksi != AksiSehat {
		t.Fatalf("probe berhasil di seberang lompatan: aksi %v, mau AksiSehat", aksi)
	}
}

// Pins the FAILURE DIRECTION: a threshold left unset behaves like the old version (acting
// on a single failure) rather than like a health check that is dead.
func TestScorerZeroThresholdMeansOne(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat}
	if aksi, _, _ := p.Value(true, normalized()); aksi != AksiTindak {
		t.Fatalf("ambang 0: aksi %v, mau AksiTindak (berlaku seperti 1)", aksi)
	}
}
