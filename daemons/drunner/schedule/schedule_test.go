package schedule

import (
	"strings"
	"testing"
	"time"
)

// STATED LIMIT. What is tested here is only the pure decision: when a schedule fires. That
// a firing unit actually runs, that a stuck run is killed along with its children, and that
// a unit stopped by the operator is not scheduled — all of that is proven by
// fixture/jadwal-proof.sh.
//
// Conversely, suppressing missed ticks (TestDue…) can ONLY be proven here: a script has no
// way to make the machine sleep, and `kill -STOP` keeps the wall clock advancing so it is no
// imitation of one.

func clock(t *testing.T, s string) time.Time {
	t.Helper()
	w, err := time.ParseInLocation("2006-01-02 15:04:05", s, time.UTC)
	if err != nil {
		t.Fatalf("clock uji %q tak terbaca: %v", s, err)
	}
	return w
}

func cron(t *testing.T, s string) Cron {
	t.Helper()
	c, err := ParseCron(s)
	if err != nil {
		t.Fatalf("ParseCron(%q) failed: %v", s, err)
	}
	return c
}

func next(t *testing.T, ekspresi, dari string) string {
	t.Helper()
	n := cron(t, ekspresi).Next(clock(t, dari))
	if n.IsZero() {
		return "(tak pernah)"
	}
	return n.Format("2006-01-02 15:04:05")
}

func TestNextCrossesBoundary(t *testing.T) {
	kasus := []struct{ ekspresi, dari, mau string }{
		{"*/5 * * * *", "2026-03-01 10:02:30", "2026-03-01 10:05:00"},
		// Seconds are dropped: a firing lands exactly on second zero rather than drifting
		// bit by bit each round.
		{"* * * * *", "2026-03-01 10:02:59", "2026-03-01 10:03:00"},
		{"0 * * * *", "2026-03-01 10:00:00", "2026-03-01 11:00:00"},
		{"30 2 * * *", "2026-03-01 03:00:00", "2026-03-02 02:30:00"},
		{"0 0 1 * *", "2026-03-15 12:00:00", "2026-04-01 00:00:00"},
		{"0 0 1 1 *", "2026-06-01 00:00:00", "2027-01-01 00:00:00"},
		// 29 February: skipped for three years, then fires in the leap year.
		{"0 0 29 2 *", "2026-03-01 00:00:00", "2028-02-29 00:00:00"},
		{"0 9 * * 1", "2026-03-01 00:00:00", "2026-03-02 09:00:00"}, // Senin
		{"15,45 * * * *", "2026-03-01 10:20:00", "2026-03-01 10:45:00"},
		{"0 8-10 * * *", "2026-03-01 10:30:00", "2026-03-02 08:00:00"},
		{"0 0 * * 0", "2026-03-02 00:00:00", "2026-03-08 00:00:00"}, // Minggu
		{"0 0 * * 7", "2026-03-02 00:00:00", "2026-03-08 00:00:00"}, // 7 == Minggu
	}
	for _, k := range kasus {
		if dapat := next(t, k.ekspresi, k.dari); dapat != k.mau {
			t.Errorf("Next(%q, %s) = %s, mau %s", k.ekspresi, k.dari, dapat, k.mau)
		}
	}
}

// The Vixie rule: day-of-month and day-of-week, when both are restricted, are OR-ed rather
// than AND-ed. Tested in BOTH directions — "0 0 13 * 5" has to fire on a 13th that is not a
// Friday, and on a Friday that is not the 13th. Were it AND-ed, only one of these two
// assertions would go red, so both are needed.
func TestVixieDayOfMonthOrDayOfWeek(t *testing.T) {
	// 2026-03-13 is a Friday; 2026-04-13 is a Monday.
	if dapat := next(t, "0 0 13 * 5", "2026-04-01 00:00:00"); dapat != "2026-04-03 00:00:00" {
		t.Errorf("Jumat yang bukan tanggal 13 harus menyala, dapat %s", dapat)
	}
	if dapat := next(t, "0 0 13 * 5", "2026-04-11 00:00:00"); dapat != "2026-04-13 00:00:00" {
		t.Errorf("tanggal 13 yang bukan Jumat harus menyala, dapat %s", dapat)
	}
	// The control case: when only ONE is restricted there is no OR — the restricted one is
	// the only thing that applies.
	if dapat := next(t, "0 0 13 * *", "2026-04-01 00:00:00"); dapat != "2026-04-13 00:00:00" {
		t.Errorf("tanggal saja: %s", dapat)
	}
	if dapat := next(t, "0 0 * * 5", "2026-04-11 00:00:00"); dapat != "2026-04-17 00:00:00" {
		t.Errorf("hari-pekan saja: %s", dapat)
	}
}

func TestParseCronRejects(t *testing.T) {
	kasus := []struct{ ekspresi, potongan string }{
		{"* * * *", "butuh 5 field"},
		{"* * * * * *", "butuh 5 field"},
		{"60 * * * *", "di luar jangkauan"},
		{"* 24 * * *", "di luar jangkauan"},
		{"* * 0 * *", "di luar jangkauan"},
		{"* * * 13 *", "di luar jangkauan"},
		{"* * * * 8", "di luar jangkauan"},
		{"* * * JAN *", "bukan angka"},
		{"0 0 * * MON", "bukan angka"},
		{"*/0 * * * *", "langkah"},
		{"10-5 * * * *", "terbalik"},
		{"@daily", "butuh 5 field"},
	}
	for _, k := range kasus {
		_, err := ParseCron(k.ekspresi)
		if err == nil {
			t.Errorf("ParseCron(%q) diterima — seharusnya ditolak", k.ekspresi)
			continue
		}
		if !strings.Contains(err.Error(), k.potongan) {
			t.Errorf("ParseCron(%q) galatnya %q, mau memuat %q", k.ekspresi, err, k.potongan)
		}
	}
}

// An expression that is syntactically valid but never fires has to be rejected AT PARSE
// TIME. Otherwise its unit sits scheduled forever without a single error — and that is
// exactly the hardest failure shape to see in this package.
func TestScheduleThatNeverFiresRejected(t *testing.T) {
	_, err := Parse(map[string]any{"cron": "0 0 30 2 *"})
	if err == nil {
		t.Fatal("30 Februari diterima — unitnya akan diam selamanya tanpa sebab")
	}
	if !strings.Contains(err.Error(), "tak pernah menyala") {
		t.Fatalf("galatnya %q tak menyebutkan sebabnya", err)
	}
	// The control case: 29 February DOES exist, it is merely rare. It has to be accepted.
	if _, err := Parse(map[string]any{"cron": "0 0 29 2 *"}); err != nil {
		t.Fatalf("29 Februari ditolak: %v", err)
	}
}

func TestParseRejectsUnusableBlock(t *testing.T) {
	kasus := []struct {
		nama     string
		blok     map[string]any
		potongan string
	}{
		{"cron dan every bersamaan", map[string]any{"cron": "* * * * *", "every": "60s"}, "ditulis bersamaan"},
		{"tanpa keduanya", map[string]any{"overlap": "skip"}, "tak ada yang menentukan"},
		{"kunci asing", map[string]any{"every": "60s", "interval": "30s"}, "tak dikenal"},
		{"overlap ngawur", map[string]any{"every": "60s", "overlap": "kadang"}, "tak dikenal"},
		{"every bukan durasi", map[string]any{"every": "setiap hari"}, "bukan durasi"},
		{"every terlalu rapat", map[string]any{"every": "100ms"}, "lebih rapat"},
		{"timeout nol", map[string]any{"every": "60s", "timeout": "0s"}, "lebih dari nol"},
	}
	for _, k := range kasus {
		_, err := Parse(k.blok)
		if err == nil {
			t.Errorf("%s: diterima — seharusnya ditolak", k.nama)
			continue
		}
		if !strings.Contains(err.Error(), k.potongan) {
			t.Errorf("%s: galatnya %q, mau memuat %q", k.nama, err, k.potongan)
		}
	}
}

func TestParseDefaults(t *testing.T) {
	j, err := Parse(map[string]any{"every": "60s"})
	if err != nil {
		t.Fatalf("blok minimal ditolak: %v", err)
	}
	if j.Overlap != OverlapSkip {
		t.Errorf("overlap bawaan = %q, mau skip", j.Overlap)
	}
	if j.Tenggat != TenggatBawaan {
		t.Errorf("tenggat bawaan = %s, mau %s", j.Tenggat, TenggatBawaan)
	}
	if j.Setiap != time.Minute {
		t.Errorf("setiap = %s, mau 1m", j.Setiap)
	}
}

// THIS IS WHAT NO SCRIPT CAN PROVE. A machine asleep for eight hours leaves an "every: 60s"
// schedule 480 ticks behind. The correct answer: one run, then the schedule is reset
// FORWARD. The wrong one — computing from the old schedule — fires it 480 times in a row,
// and not one of those 480 produces an error.
func TestDueSuppressesMissedTick(t *testing.T) {
	j, err := Parse(map[string]any{"every": "60s"})
	if err != nil {
		t.Fatal(err)
	}
	sekarang := clock(t, "2026-03-01 08:00:00")
	tertinggal := sekarang.Add(-8 * time.Hour)

	jalankan, baru := Due(sekarang, tertinggal, j)
	if !jalankan {
		t.Fatal("jadwal yang sudah lewat 8 jam tidak dijalankan sama sekali")
	}
	if !baru.After(sekarang) {
		t.Fatalf("jadwal berikutnya %s tidak di depan %s — tick berikutnya akan menyala lagi seketika, dan begitu seterusnya",
			baru, sekarang)
	}
	if selisih := baru.Sub(sekarang); selisih != time.Minute {
		t.Fatalf("jadwal berikutnya %s sesudah sekarang, mau tepat 1m — ia harus dihitung dari SEKARANG, bukan dari jadwal yang terlewat",
			selisih)
	}

	// Count how many times it would fire if ticks ran without the clock advancing. The
	// answer has to be one. An implementation computing from the old schedule yields 480
	// here.
	n := 0
	b := tertinggal
	for i := 0; i < 1000; i++ {
		running, bb := Due(sekarang, b, j)
		b = bb
		if running {
			n++
			continue
		}
		break
	}
	if n != 1 {
		t.Fatalf("tick yang tertinggal menyala %d kali dalam satu saat yang sama, mau 1", n)
	}
}

func TestDueNotYet(t *testing.T) {
	j, _ := Parse(map[string]any{"every": "60s"})
	sekarang := clock(t, "2026-03-01 08:00:00")
	nanti := sekarang.Add(30 * time.Second)

	jalankan, baru := Due(sekarang, nanti, j)
	if jalankan {
		t.Fatal("menyala sebelum waktunya")
	}
	if !baru.Equal(nanti) {
		t.Fatalf("jadwal bergeser jadi %s padahal belum menyala — jadwal yang bergeser tiap tick tak pernah tercapai", baru)
	}
}

// A newly registered unit (next = zero) does NOT fire immediately. Were it to, every runner
// restart would trigger a wave of runs nobody ever asked for — and the runner is restarted
// every time its binary is rebuilt.
func TestRegistrationDoesNotFireImmediately(t *testing.T) {
	j, _ := Parse(map[string]any{"every": "60s"})
	sekarang := clock(t, "2026-03-01 08:00:00")

	jalankan, baru := Due(sekarang, time.Time{}, j)
	if jalankan {
		t.Fatal("unit menyala pada saat didaftarkan")
	}
	if !baru.After(sekarang) {
		t.Fatalf("jadwal pertama %s tidak di depan %s", baru, sekarang)
	}
}

func TestGap(t *testing.T) {
	j, _ := Parse(map[string]any{"every": "5m"})
	if d := j.Gap(clock(t, "2026-03-01 08:00:00")); d != 5*time.Minute {
		t.Errorf("jarak every = %s, mau 5m", d)
	}
	c, _ := Parse(map[string]any{"cron": "*/10 * * * *"})
	if d := c.Gap(clock(t, "2026-03-01 08:00:00")); d != 10*time.Minute {
		t.Errorf("jarak cron = %s, mau 10m", d)
	}
}

// String is used by discovery.Stamp. A wobbling stamp makes every scan look like a manifest
// change; a stamp that does not change when the schedule does means a new schedule is never
// installed.
func TestStringStableAndSensitive(t *testing.T) {
	a, _ := Parse(map[string]any{"cron": "*/5 * * * *", "overlap": "skip", "timeout": "5m"})
	for i := 0; i < 50; i++ {
		b, _ := Parse(map[string]any{"timeout": "5m", "overlap": "skip", "cron": "*/5 * * * *"})
		if a.String() != b.String() {
			t.Fatalf("String() goyah: %q vs %q", a.String(), b.String())
		}
	}
	c, _ := Parse(map[string]any{"cron": "*/5 * * * *", "overlap": "queue", "timeout": "5m"})
	if a.String() == c.String() {
		t.Fatal("overlap berubah tapi String() sama — jadwal barunya tak akan pernah terpasang")
	}
	d, _ := Parse(map[string]any{"cron": "*/6 * * * *", "overlap": "skip", "timeout": "5m"})
	if a.String() == d.String() {
		t.Fatal("ekspresi cron berubah tapi String() sama")
	}
}
