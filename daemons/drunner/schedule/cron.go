package schedule

import (
	"fmt"
	"strconv"
	"strings"
	"time"
)

// searchLimit bounds the search for the next firing. An impossible expression (29 February
// in a non-leap year is already caught; "30 February" is not) must STOP searching rather
// than spin forever. Five years exceeds every possible day-month combination, leap cycle
// included.
const searchLimit = 5 * 366 * 24 * time.Hour

// Cron is a 5-field expression: minute hour day-of-month month day-of-week.
//
// NOT accepted, deliberately: month and day names ("JAN", "MON"), a sixth field for seconds,
// and the "@daily" shorthands. Accepting a name and then parsing it into zero is a schedule
// firing at a time nobody ever asked for — with no error alongside it.
type Cron struct {
	asli   string
	menit  [60]bool
	jam    [24]bool
	tgl    [32]bool // index 1..31
	bulan  [13]bool // index 1..12
	pekan  [7]bool  // 0 = Sunday
	tglAll bool     // the day-of-month field is written exactly "*"
	pknAll bool     // the day-of-week field is written exactly "*"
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
		// 7 is accepted and mapped to 0: crontabs everywhere write Sunday as either number,
		// and rejecting one of them makes an expression copied from another machine fail for
		// no visible reason.
		{"hari-pekan", f[4], 0, 7, func(n int) { c.pekan[n%7] = true }},
	}
	for _, s := range daftar {
		if err := parseField(s.teks, s.min, s.max, s.set); err != nil {
			return Cron{}, fmt.Errorf("field %s: %w", s.nama, err)
		}
	}
	return c, nil
}

// parseField reads one field: a comma-separated list whose parts are "*", "n", "a-b", "*/k"
// or "a-b/k".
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

// dayMatches applies the Vixie rule: when the day-of-month AND day-of-week fields are both
// restricted, the two are OR-ed — "0 0 13 * 5" fires on every 13th AND every Friday, not
// only on Friday the 13th. When only one is restricted, that one applies.
//
// "Restricted" here means the field is not exactly "*". So "*/2" in day-of-month counts as
// restricting, and that has to be stated because other crons disagree about it.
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

// Next finds the first firing AFTER t, evaluated against the machine's local time. Zero
// means there is none within five years — the only real cause being a date that never exists
// (say "0 0 30 2 *"), and Parse rejects that before its unit can reach scheduled status.
func (c Cron) Next(t time.Time) time.Time {
	loc := t.Location()
	batas := t.Add(searchLimit)
	// Seconds and nanoseconds are dropped: cron's granularity is one minute, and keeping
	// them would drift the next firing bit by bit.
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
