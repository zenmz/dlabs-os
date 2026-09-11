// Uji di sini tak membaca jam dan tak menyentuh filesystem — itulah alasan
// keputusan health dipisah jadi fungsi murni di lompat.go. Perilaku runtime-nya
// (bahwa runner benar-benar TIDAK membunuh unit yang pulih sebelum ambang, dan
// benar-benar mengampuni probe yang jaraknya melompat) dibuktikan
// fixture/sehat-proof.sh dan fixture/lompat-proof.sh.
package sehat

import (
	"testing"
	"time"
)

const (
	interval = 15 * time.Second
	tenggat  = 5 * time.Second
)

func TestMelompat(t *testing.T) {
	kasus := []struct {
		nama string
		j    Jeda
		mau  bool
	}{
		{"irama normal", Jeda{AntarProbe: 15 * time.Second, LamaProbe: time.Millisecond}, false},
		{"jitter sedikit di atas interval", Jeda{AntarProbe: 18 * time.Second, LamaProbe: time.Millisecond}, false},
		{"tepat di batas belum lompat", Jeda{AntarProbe: 35 * time.Second, LamaProbe: time.Millisecond}, false},
		{"tidur semalam", Jeda{AntarProbe: 32652 * time.Second, LamaProbe: 3 * time.Second}, true},
		{"beku di tengah probe", Jeda{AntarProbe: 15 * time.Second, LamaProbe: 9 * time.Hour}, true},
		{"jam dinding mundur", Jeda{AntarProbe: -5 * time.Minute, LamaProbe: time.Millisecond}, true},
		{"probe pertama tak punya pembanding", Jeda{AntarProbe: 0, LamaProbe: time.Millisecond}, false},
	}
	for _, k := range kasus {
		t.Run(k.nama, func(t *testing.T) {
			got, sebab := Melompat(k.j, interval, tenggat)
			if got != k.mau {
				t.Fatalf("Melompat(%+v) = %v, mau %v", k.j, got, k.mau)
			}
			if got && sebab == "" {
				t.Fatal("lompatan tanpa alasan — angkanya tak akan pernah sampai ke log")
			}
		})
	}
}

// Lantai toleransi 2 detik ada supaya unit ber-interval sangat pendek tidak
// menganggap jitter penjadwal biasa sebagai lompatan waktu — kalau itu terjadi,
// kegagalan ASLI ikut diampuni dan health check-nya diam-diam tak berlaku.
func TestMelompatLantaiToleransi(t *testing.T) {
	j := Jeda{AntarProbe: 3 * time.Second, LamaProbe: time.Millisecond}
	if lompat, _ := Melompat(j, time.Second, time.Second); lompat {
		t.Fatal("jarak 3s pada interval 1s dianggap lompatan — lantai toleransi 2s tak berlaku")
	}
	j.AntarProbe = 5 * time.Second
	if lompat, _ := Melompat(j, time.Second, time.Second); !lompat {
		t.Fatal("jarak 5s pada interval 1s (batas 4s) seharusnya lompatan")
	}
}

func normal() Jeda { return Jeda{AntarProbe: interval, LamaProbe: time.Millisecond} }

func TestPenilaiMenumpukSampaiAmbang(t *testing.T) {
	p := &Penilai{Interval: interval, Tenggat: tenggat, Ambang: 3}

	for i, mau := range []Aksi{AksiBelumCukup, AksiBelumCukup, AksiTindak} {
		aksi, n, _ := p.Nilai(true, normal())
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
func TestPenilaiKeberhasilanMenolkanRentetan(t *testing.T) {
	p := &Penilai{Interval: interval, Tenggat: tenggat, Ambang: 3}

	p.Nilai(true, normal())
	p.Nilai(true, normal())
	if aksi, _, _ := p.Nilai(false, normal()); aksi != AksiSehat {
		t.Fatalf("probe berhasil mestinya AksiSehat, dapat %v", aksi)
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Nilai(true, normal()); aksi == AksiTindak {
			t.Fatalf("bertindak pada kegagalan ke-%d sesudah rentetan dinolkan — penghitungnya kumulatif, bukan berturut-turut", i+1)
		}
	}
}

func TestPenilaiLompatanMenolkanRentetan(t *testing.T) {
	p := &Penilai{Interval: interval, Tenggat: tenggat, Ambang: 3}
	lompat := Jeda{AntarProbe: 9 * time.Hour, LamaProbe: 3 * time.Second}

	p.Nilai(true, normal())
	aksi, _, sebab := p.Nilai(true, lompat)
	if aksi != AksiAbaikan {
		t.Fatalf("kegagalan sesudah lompatan: aksi %v, mau AksiAbaikan", aksi)
	}
	if sebab == "" {
		t.Fatal("pengampunan tanpa alasan — tak ada yang bisa memeriksanya di log")
	}
	for i := 0; i < 2; i++ {
		if aksi, _, _ := p.Nilai(true, normal()); aksi == AksiTindak {
			t.Fatalf("bertindak pada kegagalan ke-%d sesudah lompatan menolkan rentetan", i+1)
		}
	}
}

// Lompatan waktu bisa mengarang kegagalan; ia tak bisa mengarang keberhasilan.
// Membuang probe yang BERHASIL cuma menunda pengakuan atas unit yang sehat.
func TestPenilaiKeberhasilanSaatLompatanTetapDihitung(t *testing.T) {
	p := &Penilai{Interval: interval, Tenggat: tenggat, Ambang: 3}
	if aksi, _, _ := p.Nilai(false, Jeda{AntarProbe: 9 * time.Hour}); aksi != AksiSehat {
		t.Fatalf("probe berhasil di seberang lompatan: aksi %v, mau AksiSehat", aksi)
	}
}

// Mengunci ARAH GAGAL-nya: ambang yang lupa diisi berperilaku seperti versi
// lama (bertindak atas satu kegagalan), bukan seperti health check yang mati.
func TestPenilaiAmbangNolBerlakuSatu(t *testing.T) {
	p := &Penilai{Interval: interval, Tenggat: tenggat}
	if aksi, _, _ := p.Nilai(true, normal()); aksi != AksiTindak {
		t.Fatalf("ambang 0: aksi %v, mau AksiTindak (berlaku seperti 1)", aksi)
	}
}
