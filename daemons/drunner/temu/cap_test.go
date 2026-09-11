package temu

import (
	"drunnerd/jadwal"

	"testing"
	"time"

	"drunnerd/unit"
)

var jadwalContoh = mustJadwal(map[string]any{"cron": "* * * * *", "overlap": "skip", "timeout": "5m"})

func mustJadwal(m map[string]any) jadwal.Jadwal {
	j, err := jadwal.Urai(m)
	if err != nil {
		panic(err)
	}
	return j
}

func contoh() Hasil {
	return Hasil{Unit: []unit.Unit{
		{
			Slug: "satu", Asal: unit.AsalRepo, PathManifest: "/x/satu.json",
			Program: []string{"/bin/a", "-p", "1"}, Cwd: "/x",
			Env:   map[string]string{"PATH": "/bin", "A": "1", "B": "2"},
			Sehat: &unit.Sehat{Jenis: unit.SehatHTTP, URL: "http://x/h", Ambang: 3, Interval: time.Second},
		},
		{
			Slug: "dua", Asal: unit.AsalRepo, PathManifest: "/x/dua.json",
			Program: []string{"/bin/b"}, Cwd: "/x",
			Env:    map[string]string{"PATH": "/bin"},
			Tipe:   unit.TipeOneshot,
			Jadwal: &jadwalContoh,
		},
	}}
}

// Cap dihitung ratusan kali sehari oleh pemindai. Kalau ia goyah oleh urutan
// iterasi peta Go, tiap pembacaan terlihat seperti perubahan — dan runner
// memasang ulang seluruh unit berulang-ulang tanpa ada yang menyunting apa pun.
func TestCapTakGoyahAntarPemanggilan(t *testing.T) {
	pertama := Cap(contoh())
	for i := 0; i < 200; i++ {
		if c := Cap(contoh()); c != pertama {
			t.Fatalf("cap berubah pada pemanggilan ke-%d tanpa satu pun perubahan: %s != %s", i, c, pertama)
		}
	}
}

func TestCapTakBergantungUrutanMasukan(t *testing.T) {
	h := contoh()
	terbalik := Hasil{Unit: []unit.Unit{h.Unit[1], h.Unit[0]}}
	if Cap(h) != Cap(terbalik) {
		t.Fatalf("cap bergantung urutan slice masukan")
	}
}

// Inilah alasan cap tidak boleh sekadar memakai Sidik(). health.failures tak
// mengubah argv, jadi sidiknya identik dan tak ada proses yang perlu direstart —
// tapi nilai barunya tetap harus TERPASANG. Cap yang buta terhadapnya membuat
// pemindai tak pernah memanggil Muat, dan perubahan itu tak berlaku sampai ada
// yang merestart runner dengan tangan.
func TestCapBerubahSaatKebijakanBerubahWalauSidikTetap(t *testing.T) {
	a := contoh()
	b := contoh()
	b.Unit[0].Sehat.Ambang = 5

	if a.Unit[0].Sidik() != b.Unit[0].Sidik() {
		t.Fatalf("prasyarat uji gugur: sidik ikut berubah, jadi uji ini tak menguji apa pun")
	}
	if Cap(a) == Cap(b) {
		t.Fatalf("cap tak berubah saat health.failures berubah — perubahan kebijakan tak akan pernah terpasang")
	}
}

func TestCapBerubahSaatPortAtauSocketBerubah(t *testing.T) {
	for _, k := range []struct {
		nama string
		ubah func(*unit.Unit)
	}{
		{"port", func(u *unit.Unit) { u.Port = 3030 }},
		{"socket", func(u *unit.Unit) { u.Socket = "/tmp/x.sock" }},
		{"butuh", func(u *unit.Unit) { u.Butuh = []string{"dua"} }},
		{"rusak", func(u *unit.Unit) { u.Rusak = "manifest tak bisa diurai" }},
	} {
		t.Run(k.nama, func(t *testing.T) {
			a := contoh()
			b := contoh()
			k.ubah(&b.Unit[0])
			if Cap(a) == Cap(b) {
				t.Fatalf("cap buta terhadap perubahan %s", k.nama)
			}
		})
	}
}

// Jadwal ada di luar Sidik(): mengubahnya tak mengubah argv, jadi tak ada
// proses yang perlu dijalankan ulang. Tapi ia tetap harus TERPASANG — cap yang
// buta terhadapnya membuat ekspresi cron baru tak pernah berlaku sampai runner
// direstart dengan tangan, dan tak ada satu pun galat yang menyertainya.
func TestCapBerubahSaatJadwalBerubahWalauSidikTetap(t *testing.T) {
	a := contoh()
	b := contoh()
	lain := mustJadwal(map[string]any{"cron": "*/5 * * * *", "overlap": "skip", "timeout": "5m"})
	b.Unit[1].Jadwal = &lain

	if a.Unit[1].Sidik() != b.Unit[1].Sidik() {
		t.Fatalf("prasyarat uji gugur: sidik ikut berubah, jadi uji ini tak menguji apa pun")
	}
	if Cap(a) == Cap(b) {
		t.Fatalf("cap tak berubah saat ekspresi cron berubah — jadwal barunya tak akan pernah terpasang")
	}
}

// Cap memuat jadwal, dan bentuknya harus stabil: jadwal yang goyah membuat tiap
// tick terlihat seperti perubahan manifest.
func TestCapStabilWalauUnitPunyaJadwal(t *testing.T) {
	pertama := Cap(contoh())
	for i := 0; i < 200; i++ {
		if Cap(contoh()) != pertama {
			t.Fatalf("cap goyah pada unit yang punya blok jadwal")
		}
	}
}

// --- Penentu ---

func TestPenentuMenolakCapYangCumaMunculSekali(t *testing.T) {
	var p Penentu
	p.Pasang("a")

	if p.Nilai("a") {
		t.Fatalf("cap yang sama dengan yang terpasang tak boleh dipasang ulang")
	}
	if p.Nilai("rusak") {
		t.Fatalf("cap baru dipasang pada pembacaan PERTAMA — manifest yang tertangkap setengah tertulis akan menghentikan daemon sehat")
	}
	// Manifest selesai ditulis, isinya kembali seperti semula.
	if p.Nilai("a") {
		t.Fatalf("kembali ke cap yang sudah terpasang tak boleh memicu apa pun")
	}
	// Dan calon yang menggantung harus benar-benar dibatalkan, bukan sekadar
	// dilewati: kalau tidak, kemunculan "rusak" berikutnya langsung lolos.
	if p.Nilai("rusak") {
		t.Fatalf("calon lama tidak dibatalkan — cap sekali-muncul lolos di kesempatan berikutnya")
	}
}

func TestPenentuMenerimaCapYangBertahanDuaKali(t *testing.T) {
	var p Penentu
	p.Pasang("a")

	if p.Nilai("b") {
		t.Fatalf("pembacaan pertama tak boleh langsung dipasang")
	}
	if !p.Nilai("b") {
		t.Fatalf("cap yang bertahan dua pembacaan HARUS dipasang")
	}
	if p.Nilai("b") {
		t.Fatalf("cap yang sudah terpasang dipasang dua kali")
	}
}

// Kontrol untuk penantian di atas: manifest yang rusak dan DIBIARKAN rusak harus
// tetap sampai ke runner. Kalau tidak, "tunggu sampai mantap" berubah jadi
// "abaikan manifest rusak selamanya", dan unitnya tak pernah dilaporkan rusak.
func TestPenentuTetapMemasangKerusakanYangBertahan(t *testing.T) {
	var p Penentu
	p.Pasang("a")

	p.Nilai("rusak")
	if !p.Nilai("rusak") {
		t.Fatalf("kerusakan yang bertahan tak pernah dipasang — unitnya tak akan pernah dilaporkan rusak")
	}
}

func TestPenentuTanpaPasangAwalTetapMenunggu(t *testing.T) {
	// Penentu bernilai nol punya terpasang "" — cap sungguhan tak pernah kosong,
	// jadi pembacaan pertama tetap harus menunggu konfirmasi.
	var p Penentu
	if p.Nilai("a") {
		t.Fatalf("penentu kosong memasang pembacaan pertama")
	}
	if !p.Nilai("a") {
		t.Fatalf("penentu kosong tak pernah memasang apa pun")
	}
}
