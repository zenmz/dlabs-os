package discovery

import (
	"drunnerd/schedule"

	"testing"
	"time"

	"drunnerd/unit"
)

var sampleSchedule = mustSchedule(map[string]any{"cron": "* * * * *", "overlap": "skip", "timeout": "5m"})

func mustSchedule(m map[string]any) schedule.Schedule {
	j, err := schedule.Parse(m)
	if err != nil {
		panic(err)
	}
	return j
}

func sample() Result {
	return Result{Unit: []unit.Unit{
		{
			Slug: "satu", Origin: unit.AsalRepo, PathManifest: "/x/satu.json",
			Program: []string{"/bin/a", "-p", "1"}, Cwd: "/x",
			Env:    map[string]string{"PATH": "/bin", "A": "1", "B": "2"},
			Health: &unit.Health{Jenis: unit.SehatHTTP, URL: "http://x/h", Ambang: 3, Interval: time.Second},
		},
		{
			Slug: "dua", Origin: unit.AsalRepo, PathManifest: "/x/dua.json",
			Program: []string{"/bin/b"}, Cwd: "/x",
			Env:      map[string]string{"PATH": "/bin"},
			Kind:     unit.TipeOneshot,
			Schedule: &sampleSchedule,
		},
	}}
}

// Stamp dihitung ratusan kali sehari oleh pemindai. Kalau ia goyah oleh urutan
// iterasi peta Go, tiap pembacaan terlihat seperti perubahan — dan runner
// memasang ulang seluruh unit berulang-ulang tanpa ada yang menyunting apa pun.
func TestStampStableAcrossCalls(t *testing.T) {
	pertama := Stamp(sample())
	for i := 0; i < 200; i++ {
		if c := Stamp(sample()); c != pertama {
			t.Fatalf("cap berubah pada pemanggilan ke-%d tanpa satu pun perubahan: %s != %s", i, c, pertama)
		}
	}
}

func TestStampIndependentOfInputOrder(t *testing.T) {
	h := sample()
	terbalik := Result{Unit: []unit.Unit{h.Unit[1], h.Unit[0]}}
	if Stamp(h) != Stamp(terbalik) {
		t.Fatalf("cap bergantung urutan slice masukan")
	}
}

// Inilah alasan cap tidak boleh sekadar memakai Fingerprint(). health.failures tak
// mengubah argv, jadi sidiknya identik dan tak ada proses yang perlu direstart —
// tapi nilai barunya tetap harus TERPASANG. Stamp yang buta terhadapnya membuat
// pemindai tak pernah memanggil Load, dan perubahan itu tak berlaku sampai ada
// yang merestart runner dengan tangan.
func TestStampChangesWhenPolicyChangesEvenIfFingerprintHolds(t *testing.T) {
	a := sample()
	b := sample()
	b.Unit[0].Health.Ambang = 5

	if a.Unit[0].Fingerprint() != b.Unit[0].Fingerprint() {
		t.Fatalf("prasyarat uji gugur: sidik ikut berubah, jadi uji ini tak menguji apa pun")
	}
	if Stamp(a) == Stamp(b) {
		t.Fatalf("cap tak berubah saat health.failures berubah — perubahan kebijakan tak akan pernah terpasang")
	}
}

func TestStampChangesWhenPortOrSocketChanges(t *testing.T) {
	for _, k := range []struct {
		nama string
		ubah func(*unit.Unit)
	}{
		{"port", func(u *unit.Unit) { u.Port = 3030 }},
		{"socket", func(u *unit.Unit) { u.Socket = "/tmp/x.sock" }},
		{"butuh", func(u *unit.Unit) { u.Butuh = []string{"dua"} }},
		{"rusak", func(u *unit.Unit) { u.Broken = "manifest tak bisa diurai" }},
	} {
		t.Run(k.nama, func(t *testing.T) {
			a := sample()
			b := sample()
			k.ubah(&b.Unit[0])
			if Stamp(a) == Stamp(b) {
				t.Fatalf("cap buta terhadap perubahan %s", k.nama)
			}
		})
	}
}

// Schedule ada di luar Fingerprint(): mengubahnya tak mengubah argv, jadi tak ada
// proses yang perlu dijalankan ulang. Tapi ia tetap harus TERPASANG — cap yang
// buta terhadapnya membuat ekspresi cron baru tak pernah berlaku sampai runner
// direstart dengan tangan, dan tak ada satu pun galat yang menyertainya.
func TestStampChangesWhenScheduleChangesEvenIfFingerprintHolds(t *testing.T) {
	a := sample()
	b := sample()
	lain := mustSchedule(map[string]any{"cron": "*/5 * * * *", "overlap": "skip", "timeout": "5m"})
	b.Unit[1].Schedule = &lain

	if a.Unit[1].Fingerprint() != b.Unit[1].Fingerprint() {
		t.Fatalf("prasyarat uji gugur: sidik ikut berubah, jadi uji ini tak menguji apa pun")
	}
	if Stamp(a) == Stamp(b) {
		t.Fatalf("cap tak berubah saat ekspresi cron berubah — jadwal barunya tak akan pernah terpasang")
	}
}

// Stamp memuat jadwal, dan bentuknya harus stabil: jadwal yang goyah membuat tiap
// tick terlihat seperti perubahan manifest.
func TestStampStableEvenWhenUnitHasSchedule(t *testing.T) {
	pertama := Stamp(sample())
	for i := 0; i < 200; i++ {
		if Stamp(sample()) != pertama {
			t.Fatalf("cap goyah pada unit yang punya blok jadwal")
		}
	}
}

// --- Decider ---

func TestDeciderRejectsStampSeenOnlyOnce(t *testing.T) {
	var p Decider
	p.Install("a")

	if p.Value("a") {
		t.Fatalf("cap yang sama dengan yang terpasang tak boleh dipasang ulang")
	}
	if p.Value("rusak") {
		t.Fatalf("cap baru dipasang pada pembacaan PERTAMA — manifest yang tertangkap setengah tertulis akan menghentikan daemon sehat")
	}
	// Manifest selesai ditulis, isinya kembali seperti semula.
	if p.Value("a") {
		t.Fatalf("kembali ke cap yang sudah terpasang tak boleh memicu apa pun")
	}
	// Dan calon yang menggantung harus benar-benar dibatalkan, bukan sekadar
	// dilewati: kalau tidak, kemunculan "rusak" berikutnya langsung lolos.
	if p.Value("rusak") {
		t.Fatalf("calon lama tidak dibatalkan — cap sekali-muncul lolos di kesempatan berikutnya")
	}
}

func TestDeciderAcceptsStampSurvivingTwoReads(t *testing.T) {
	var p Decider
	p.Install("a")

	if p.Value("b") {
		t.Fatalf("pembacaan pertama tak boleh langsung dipasang")
	}
	if !p.Value("b") {
		t.Fatalf("cap yang bertahan dua pembacaan HARUS dipasang")
	}
	if p.Value("b") {
		t.Fatalf("cap yang sudah terpasang dipasang dua kali")
	}
}

// Kontrol untuk penantian di atas: manifest yang rusak dan DIBIARKAN rusak harus
// tetap sampai ke runner. Kalau tidak, "wait sampai mantap" berubah jadi
// "abaikan manifest rusak selamanya", dan unitnya tak pernah dilaporkan rusak.
func TestDeciderStillInstallsPersistentBreakage(t *testing.T) {
	var p Decider
	p.Install("a")

	p.Value("rusak")
	if !p.Value("rusak") {
		t.Fatalf("kerusakan yang bertahan tak pernah dipasang — unitnya tak akan pernah dilaporkan rusak")
	}
}

func TestDeciderWithoutInitialPairStillWaits(t *testing.T) {
	// Decider bernilai nol punya terpasang "" — cap sungguhan tak pernah kosong,
	// jadi pembacaan pertama tetap harus menunggu konfirmasi.
	var p Decider
	if p.Value("a") {
		t.Fatalf("penentu kosong memasang pembacaan pertama")
	}
	if !p.Value("a") {
		t.Fatalf("penentu kosong tak pernah memasang apa pun")
	}
}
