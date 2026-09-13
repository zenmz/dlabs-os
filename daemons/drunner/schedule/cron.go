package schedule

import (
	"fmt"
	"strconv"
	"strings"
	"time"
)

// searchLimit membatasi pencarian nyala berikutnya. Ekspresi yang mustahil
// (29 Februari di tahun yang tak kabisat sudah tertangkap; "30 Februari" tidak)
// harus BERHENTI mencari, bukan memutar selamanya. Lima tahun melampaui setiap
// kombinasi tanggal-bulan yang mungkin, termasuk siklus kabisat.
const searchLimit = 5 * 366 * 24 * time.Hour

// Cron adalah ekspresi 5 field: menit jam tanggal bulan hari-pekan.
//
// Yang TIDAK diterima, dan sengaja: nama bulan/hari ("JAN", "MON"), field ke-6
// untuk detik, dan pintasan "@daily". Menerima nama lalu menguraikannya jadi
// angka nol adalah jadwal yang menyala pada clock yang tak pernah diminta
// siapa pun — dan tak ada galat yang menyertainya.
type Cron struct {
	asli   string
	menit  [60]bool
	jam    [24]bool
	tgl    [32]bool // indeks 1..31
	bulan  [13]bool // indeks 1..12
	pekan  [7]bool  // 0 = Minggu
	tglAll bool     // field tanggal ditulis persis "*"
	pknAll bool     // field hari-pekan ditulis persis "*"
}

func ParseCron(s string) (Cron, error) {
	f := strings.Fields(strings.TrimSpace(s))
	if len(f) != 5 {
		return Cron{}, fmt.Errorf("butuh 5 field (menit jam tanggal bulan hari-pekan), dapat %d: %q", len(f), s)
	}

	c := Cron{asli: strings.Join(f, " "), tglAll: f[2] == "*", pknAll: f[4] == "*"}

	type sasaran struct {
		nama     string
		teks     string
		min, max int
		set      func(int)
	}
	daftar := []sasaran{
		{"menit", f[0], 0, 59, func(n int) { c.menit[n] = true }},
		{"jam", f[1], 0, 23, func(n int) { c.jam[n] = true }},
		{"tanggal", f[2], 1, 31, func(n int) { c.tgl[n] = true }},
		{"bulan", f[3], 1, 12, func(n int) { c.bulan[n] = true }},
		// 7 diterima dan dipetakan ke 0: crontab di mana-mana menulis Minggu
		// dengan kedua angka itu, dan menolak salah satunya membuat ekspresi
		// yang disalin dari mesin lain failed tanpa sebab yang jelas.
		{"hari-pekan", f[4], 0, 7, func(n int) { c.pekan[n%7] = true }},
	}
	for _, s := range daftar {
		if err := parseField(s.teks, s.min, s.max, s.set); err != nil {
			return Cron{}, fmt.Errorf("field %s: %w", s.nama, err)
		}
	}
	return c, nil
}

// parseField membaca satu field: daftar dipisah koma, tiap bagian berupa "*",
// "n", "a-b", "*/k", atau "a-b/k".
func parseField(teks string, min, max int, set func(int)) error {
	if teks == "" {
		return fmt.Errorf("kosong")
	}
	for _, bagian := range strings.Split(teks, ",") {
		langkah := 1
		if i := strings.Index(bagian, "/"); i >= 0 {
			n, err := strconv.Atoi(bagian[i+1:])
			if err != nil || n < 1 {
				return fmt.Errorf("langkah %q pada %q harus bilangan rounded >= 1", bagian[i+1:], bagian)
			}
			langkah = n
			bagian = bagian[:i]
		}

		awal, akhir := min, max
		switch {
		case bagian == "*":
		case strings.Contains(bagian, "-"):
			p := strings.SplitN(bagian, "-", 2)
			a, err1 := strconv.Atoi(p[0])
			b, err2 := strconv.Atoi(p[1])
			if err1 != nil || err2 != nil {
				return fmt.Errorf("jangkauan %q bukan angka (nama seperti JAN/MON tidak diterima)", bagian)
			}
			if a > b {
				return fmt.Errorf("jangkauan %q terbalik", bagian)
			}
			awal, akhir = a, b
		default:
			n, err := strconv.Atoi(bagian)
			if err != nil {
				return fmt.Errorf("%q bukan angka (nama seperti JAN/MON tidak diterima)", bagian)
			}
			awal, akhir = n, n
		}

		if awal < min || akhir > max {
			return fmt.Errorf("%q di luar jangkauan %d-%d", bagian, min, max)
		}
		for n := awal; n <= akhir; n += langkah {
			set(n)
		}
	}
	return nil
}

func (c Cron) String() string { return c.asli }

// dayMatches menerapkan aturan Vixie: kalau field tanggal DAN field hari-pekan
// sama-sama dibatasi, keduanya di-OR — "0 0 13 * 5" menyala tiap tanggal 13
// DAN tiap Jumat, bukan hanya Jumat tanggal 13. Kalau cuma salah satu yang
// dibatasi, yang itulah yang berlaku.
//
// "Dibatasi" di sini berarti field-nya bukan persis "*". Jadi "*/2" pada
// tanggal ikut membatasi, dan itu perlu dinyatakan karena cron lain berbeda
// pendapat soal ini.
func (c Cron) dayMatches(t time.Time) bool {
	tgl := c.tgl[t.Day()]
	pkn := c.pekan[int(t.Weekday())]
	switch {
	case c.tglAll && c.pknAll:
		return true
	case c.tglAll:
		return pkn
	case c.pknAll:
		return tgl
	default:
		return tgl || pkn
	}
}

// Next mencari saat menyala pertama SESUDAH t, dinilai pada jam lokal mesin.
// Zero berarti tak ada dalam lima tahun ke depan — satu-satunya sebab yang
// nyata adalah tanggal yang tak pernah ada (mis. "0 0 30 2 *"), dan Parse
// menolaknya sebelum unitnya sempat berstatus scheduled.
func (c Cron) Next(t time.Time) time.Time {
	loc := t.Location()
	batas := t.Add(searchLimit)
	// Detik dan nanodetik dibuang: granularitas cron adalah satu menit, dan
	// menyisakannya membuat nyala berikutnya bergeser sedikit demi sedikit.
	n := time.Date(t.Year(), t.Month(), t.Day(), t.Hour(), t.Minute(), 0, 0, loc).Add(time.Minute)

	for n.Before(batas) {
		switch {
		case !c.bulan[int(n.Month())]:
			n = time.Date(n.Year(), n.Month(), 1, 0, 0, 0, 0, loc).AddDate(0, 1, 0)
		case !c.dayMatches(n):
			n = time.Date(n.Year(), n.Month(), n.Day(), 0, 0, 0, 0, loc).AddDate(0, 0, 1)
		case !c.jam[n.Hour()]:
			n = time.Date(n.Year(), n.Month(), n.Day(), n.Hour(), 0, 0, 0, loc).Add(time.Hour)
		case !c.menit[n.Minute()]:
			n = n.Add(time.Minute)
		default:
			return n
		}
	}
	return time.Time{}
}
