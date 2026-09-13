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

// Stamp is computed hundreds of times a day by the scanner. Were it to wobble with Go's map
// iteration order, every read would look like a change — and the runner would reinstall
// every unit over and over without anyone editing a thing.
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

// This is why the stamp must not simply reuse Fingerprint(). health.failures changes no
// argv, so the fingerprint is identical and no process needs restarting — but the new value
// still has to be INSTALLED. A stamp blind to it means the scanner never calls Load, and
// that change does not take effect until somebody restarts the runner by hand.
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

// Schedule sits outside Fingerprint(): changing it changes no argv, so no process needs
// rerunning. But it still has to be INSTALLED — a stamp blind to it means a new cron
// expression never takes effect until the runner is restarted by hand, with not one error
// alongside it.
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

// Stamp carries the schedule, and its form has to be stable: a wobbling schedule makes
// every tick look like a manifest change.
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
	// The manifest has finished being written; its content is back to what it was.
	if p.Value("a") {
		t.Fatalf("kembali ke cap yang sudah terpasang tak boleh memicu apa pun")
	}
	// And a pending candidate has to be genuinely dropped rather than merely skipped:
	// otherwise the next appearance of "broken" passes straight through.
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

// The control case for the wait above: a manifest that is broken and STAYS broken must
// still reach the runner. Otherwise "wait until it settles" turns into "ignore broken
// manifests forever", and the unit is never reported broken.
func TestDeciderStillInstallsPersistentBreakage(t *testing.T) {
	var p Decider
	p.Install("a")

	p.Value("rusak")
	if !p.Value("rusak") {
		t.Fatalf("kerusakan yang bertahan tak pernah dipasang — unitnya tak akan pernah dilaporkan rusak")
	}
}

func TestDeciderWithoutInitialPairStillWaits(t *testing.T) {
	// A zero-valued Decider has terpasang "" — a real stamp is never empty, so the first
	// read still has to wait for confirmation.
	var p Decider
	if p.Value("a") {
		t.Fatalf("penentu kosong memasang pembacaan pertama")
	}
	if !p.Value("a") {
		t.Fatalf("penentu kosong tak pernah memasang apa pun")
	}
}
