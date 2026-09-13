// Package schedule decides WHEN a oneshot unit should run.
//
// WHY ITS OWN PACKAGE, SEPARATE FROM supervise. Every decision here is a pure function — no
// clock, no processes, no files — following the precedent of health/clockjump.go. What is
// left in supervise.Scheduler is only reading the clock and wiring things together, because
// the part that cannot be tested has to be as thin as possible.
//
// And one part here genuinely CANNOT be proven by any script on this machine: suppressing
// the ticks missed while the machine slept (see Due). A script can only freeze a process,
// and a frozen process does not freeze the wall clock — so the only place that behaviour can
// be asserted correct is `go test` over a function that takes its time as an argument.
package schedule

import (
	"fmt"
	"sort"
	"strings"
	"time"
)

type Overlap string

const (
	OverlapSkip    Overlap = "skip"  // the default
	OverlapAntre   Overlap = "queue" // at most one waiting in line
	OverlapParalel Overlap = "parallel"
	TenggatBawaan          = time.Hour
)

// testEpoch is a fixed starting point for checking whether a cron expression ever fires at
// all. Fixed rather than time.Now(), so the same manifest is accepted or rejected the same
// way on any day.
var testEpoch = time.Date(2000, 1, 1, 0, 0, 0, 0, time.UTC)

// Schedule is the parsed form of a manifest's "schedule" block. Exactly one of Cron and
// Setiap is filled — accepting both would mean one of them is never used, and no reader
// could guess which.
type Schedule struct {
	Cron    *Cron
	Setiap  time.Duration
	Overlap Overlap
	Tenggat time.Duration
}

// Parse reads the schedule block. Unlike the rest of the manifest parser, which is lenient,
// unknown keys are REJECTED here: before there was a scheduler the whole block was accepted
// verbatim without anyone reading it, and whoever writes "interval" instead of "every"
// deserves to know their setting does not apply.
func Parse(m map[string]any) (Schedule, error) {
	j := Schedule{Overlap: OverlapSkip, Tenggat: TenggatBawaan}

	dikenal := map[string]bool{"cron": true, "every": true, "overlap": true, "timeout": true}
	var asing []string
	for k := range m {
		if !dikenal[k] {
			asing = append(asing, k)
		}
	}
	if len(asing) > 0 {
		sort.Strings(asing)
		return j, fmt.Errorf("schedule memuat kunci yang tak dikenal: %s (yang dikenal: cron, every, overlap, timeout)",
			strings.Join(asing, ", "))
	}

	_, adaCron := m["cron"]
	_, adaSetiap := m["every"]
	switch {
	case adaCron && adaSetiap:
		return j, fmt.Errorf("schedule.cron dan schedule.every ditulis bersamaan — salah satunya pasti tak dipakai")
	case !adaCron && !adaSetiap:
		return j, fmt.Errorf("schedule tanpa cron maupun every — tak ada yang menentukan kapan ia running")
	case adaCron:
		s, _ := m["cron"].(string)
		if strings.TrimSpace(s) == "" {
			return j, fmt.Errorf("schedule.cron harus string ekspresi cron 5 field")
		}
		c, err := ParseCron(s)
		if err != nil {
			return j, fmt.Errorf("schedule.cron: %w", err)
		}
		// An expression that is syntactically valid but never fires ("0 0 30 2 *") is
		// rejected HERE. Let through, its unit sits scheduled forever, runs nothing, and
		// raises not one error — and whoever wrote it is entitled to believe the schedule
		// applies.
		if c.Next(testEpoch).IsZero() {
			return j, fmt.Errorf("schedule.cron %q tak pernah menyala — tak ada tanggal yang memenuhinya", c.String())
		}
		j.Cron = &c
	default:
		s, _ := m["every"].(string)
		d, err := time.ParseDuration(strings.TrimSpace(s))
		if err != nil {
			return j, fmt.Errorf("schedule.every %q bukan durasi yang sah (mis. \"60s\", \"5m\")", s)
		}
		// The lower bound is the scheduler's tick interval. Below that it cannot be
		// honoured, and a schedule that cannot be honoured is better rejected than run
		// approximately and believed.
		if d < time.Second {
			return j, fmt.Errorf("schedule.every %s lebih rapat dari satu detik — penjadwal ticking tiap detik", d)
		}
		j.Setiap = d
	}

	if v, ada := m["overlap"]; ada {
		s, _ := v.(string)
		switch Overlap(s) {
		case OverlapSkip, OverlapAntre, OverlapParalel:
			j.Overlap = Overlap(s)
		default:
			return j, fmt.Errorf("schedule.overlap %q tak dikenal (skip|queue|parallel)", s)
		}
	}

	if v, ada := m["timeout"]; ada {
		s, _ := v.(string)
		d, err := time.ParseDuration(strings.TrimSpace(s))
		if err != nil {
			return j, fmt.Errorf("schedule.timeout %q bukan durasi yang sah", s)
		}
		if d <= 0 {
			return j, fmt.Errorf("schedule.timeout harus lebih dari nol")
		}
		j.Tenggat = d
	}

	return j, nil
}

// Next returns the first firing strictly after `sesudah`. Zero means it never fires again;
// that is only possible for an impossible cron expression, and Parse has already rejected
// those.
func (j Schedule) Next(sesudah time.Time) time.Time {
	if j.Cron != nil {
		return j.Cron.Next(sesudah)
	}
	if j.Setiap > 0 {
		return sesudah.Add(j.Setiap)
	}
	return time.Time{}
}

// Gap is an estimate of the interval between firings, used by doctor to find
// timeout/overlap combinations guaranteed to miss a run. For cron it is measured from the
// next two firings, so it is an estimate — an expression whose spacing is uneven (say
// "0 9 * * 1-5") reports only the gap that applies at that moment.
func (j Schedule) Gap(sejak time.Time) time.Duration {
	if j.Setiap > 0 {
		return j.Setiap
	}
	a := j.Next(sejak)
	if a.IsZero() {
		return 0
	}
	b := j.Next(a)
	if b.IsZero() {
		return 0
	}
	return b.Sub(a)
}

func (j Schedule) String() string {
	var kapan string
	switch {
	case j.Cron != nil:
		kapan = "cron " + j.Cron.String()
	case j.Setiap > 0:
		kapan = "tiap " + j.Setiap.String()
	default:
		kapan = "?"
	}
	return fmt.Sprintf("%s, overlap=%s, tenggat=%s", kapan, j.Overlap, j.Tenggat)
}

// Due answers two things at once: does this tick fire the unit, and when is the next firing
// scheduled.
//
// ONE RULE DECIDES EVERYTHING: the next firing is computed from NOW, not from the schedule
// that was missed. A machine asleep for eight hours leaves an "every: 60s" unit 480 ticks
// behind; computing from the old schedule fires it 480 times in a row on wake — and that is
// not catching up, it is a storm nobody ever asked for. What was missed runs ONCE, then the
// schedule is reset forward.
//
// This cannot be proven by a script: `kill -STOP` freezes a process without freezing the
// wall clock, and this machine cannot be told to sleep mid-test. So the time comes in as an
// argument, and the proof lives in go test.
func Due(sekarang, next time.Time, j Schedule) (bool, time.Time) {
	if next.IsZero() {
		return false, j.Next(sekarang)
	}
	if sekarang.Before(next) {
		return false, next
	}
	return true, j.Next(sekarang)
}
