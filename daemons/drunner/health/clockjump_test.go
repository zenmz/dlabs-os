// Uji di sini tak membaca jam dan tak menyentuh filesystem — itulah alasan
// keputusan health dipisah jadi fungsi murni di lompat.go. Perilaku runtime-nya
// (bahwa runner benar-benar TIDAK membunuh unit yang pulih sebelum ambang, dan
// benar-benar mengampuni probe yang jaraknya melompat) dibuktikan
// fixture/sehat-proof.sh dan fixture/lompat-proof.sh.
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

// Lantai toleransi 2 detik ada supaya unit ber-interval sangat pendek tidak
// menganggap jitter penjadwal biasa sebagai lompatan clock — kalau itu terjadi,
// kegagalan ASLI ikut diampuni dan health check-nya diam-diam tak berlaku.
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

// Uji yang membedakan "berturut-turut" dari "kumulatif". Implementasi yang
// menghitung kumulatif lolos semua uji lain di berkas ini — dan di produksi ia
// tetap membunuh daemon sehat, hanya lebih lambat.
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

// Lompatan clock bisa mengarang kegagalan; ia tak bisa mengarang keberhasilan.
// Membuang probe yang BERHASIL cuma menunda pengakuan atas unit yang sehat.
func TestScorerSuccessDuringJumpStillCounts(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat, Ambang: 3}
	if aksi, _, _ := p.Value(false, Delay{AntarProbe: 9 * time.Hour}); aksi != AksiSehat {
		t.Fatalf("probe berhasil di seberang lompatan: aksi %v, mau AksiSehat", aksi)
	}
}

// Mengunci ARAH GAGAL-nya: ambang yang lupa diisi berperilaku seperti versi
// lama (bertindak atas satu kegagalan), bukan seperti health check yang mati.
func TestScorerZeroThresholdMeansOne(t *testing.T) {
	p := &Scorer{Interval: interval, Tenggat: tenggat}
	if aksi, _, _ := p.Value(true, normalized()); aksi != AksiTindak {
		t.Fatalf("ambang 0: aksi %v, mau AksiTindak (berlaku seperti 1)", aksi)
	}
}
