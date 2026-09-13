package supervise

import (
	"context"
	"fmt"
	"log"
	"sync"
	"time"

	"drunnerd/logbook"
	"drunnerd/schedule"
)

// SchedulerTick is the scheduler's granularity. It is also the lower bound for
// schedule.every — a schedule tighter than one second is rejected by the parser rather than
// run approximately and believed.
const SchedulerTick = time.Second

// Scheduler runs oneshot units according to their schedule.
//
// WHY SEPARATE FROM Watcher. A service unit is supervised continuously: it has backoff,
// health, and a crash-loop counter. A oneshot unit has none of those — all it has is "when
// is the next one" and "what happened last time". Forcing both into one loop means the
// restart policy quietly applies to scheduled runs, and a unit exiting with code 1 gets
// retried through backoff instead of waiting for its next schedule.
//
// The decision "does this tick fire" is NOT here. It lives in schedule.Due as a pure
// function, because its most important case — a machine asleep overnight — cannot be
// produced by any script on this machine.
type Scheduler struct {
	mu     sync.Mutex
	daftar map[string]*scheduled

	// wg counts the runs in progress so stopping the runner can WAIT for them to actually
	// die. Without it the parent process exits leaving a live run behind — an orphaned
	// daemon nobody supervises, with nothing recording that it was abandoned.
	wg sync.WaitGroup

	// akar is a ctx that lives as long as the runner. Runs derive from it rather than from
	// the caller's ctx: a `POST /units/x/run` whose client drops the connection must not
	// kill a run that has already begun.
	akar context.Context
}

type scheduled struct {
	p    *Watcher
	j    schedule.Schedule
	next time.Time

	running int                        // runs in progress
	antre   bool                       // one tick held back waiting for a run to finish
	batal   map[int]context.CancelFunc // per run number
	nomor   int
	sedang  sync.Mutex
}

func NewScheduler(akar context.Context) *Scheduler {
	return &Scheduler{daftar: map[string]*scheduled{}, akar: akar}
}

// Register puts a unit on the schedule. Its first firing is computed from NOW, so a runner
// coming back up triggers no wave of runs — and the runner is restarted every time its
// binary is rebuilt, so this is not a rare case.
func (s *Scheduler) Register(p *Watcher, j schedule.Schedule) {
	slug := p.Unit().Slug

	s.mu.Lock()
	defer s.mu.Unlock()

	// A unit already registered with the same schedule keeps its next firing. Resetting it
	// on every scan means an infrequently scheduled unit never fires at all: every five
	// seconds its schedule gets pushed forward.
	if lama, ada := s.daftar[slug]; ada && lama.j.String() == j.String() {
		return
	}

	t := &scheduled{p: p, j: j, next: j.Next(time.Now()), batal: map[int]context.CancelFunc{}}
	s.daftar[slug] = t
	p.setSchedule(t.next)
}

// Release takes a unit off the schedule and cancels any run in progress. Called when the
// operator stops a unit, when it vanishes from the manifests, or when it changes.
func (s *Scheduler) Release(slug string) {
	s.mu.Lock()
	t, ada := s.daftar[slug]
	delete(s.daftar, slug)
	s.mu.Unlock()

	if !ada {
		return
	}
	t.sedang.Lock()
	batal := t.batal
	t.batal = map[int]context.CancelFunc{}
	t.sedang.Unlock()
	for _, b := range batal {
		b()
	}
}

// WaitDone waits for every run in progress to end. It cancels nothing itself — what
// cancels is the root ctx, already closed by its caller beforehand.
func (s *Scheduler) WaitDone() { s.wg.Wait() }

func (s *Scheduler) Registered(slug string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, ada := s.daftar[slug]
	return ada
}

// Running starts the scheduler loop. It stops when ctx is cancelled; runs in progress are
// cancelled with it because their ctx derives from here.
func (s *Scheduler) Running(ctx context.Context) {
	tick := time.NewTicker(SchedulerTick)
	defer tick.Stop()

	for {
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
			s.oneTick(time.Now())
		}
	}
}

func (s *Scheduler) oneTick(sekarang time.Time) {
	s.mu.Lock()
	daftar := make([]*scheduled, 0, len(s.daftar))
	for _, t := range s.daftar {
		daftar = append(daftar, t)
	}
	s.mu.Unlock()

	for _, t := range daftar {
		jalankan, next := schedule.Due(sekarang, t.next, t.j)
		if next != t.next {
			t.next = next
			t.p.setSchedule(next)
		}
		if jalankan {
			s.trigger(t, "jadwal")
		}
	}
}

// Now runs a unit outside its schedule. It DELIBERATELY does not move the next firing:
// "run now" is a question about this moment, not an instruction to reschedule — and a
// schedule that shifts every time someone presses a button never again lands at the time the
// manifest asked for.
func (s *Scheduler) Now(slug string) error {
	s.mu.Lock()
	t, ada := s.daftar[slug]
	s.mu.Unlock()

	if !ada {
		return fmt.Errorf("%s tidak scheduled", slug)
	}
	s.trigger(t, "diminta operator")
	return nil
}

func (s *Scheduler) trigger(t *scheduled, sebab string) {
	t.sedang.Lock()
	if t.running > 0 {
		switch t.j.Overlap {
		case schedule.OverlapSkip:
			t.sedang.Unlock()
			t.p.record(logbook.Keluar, "drunner: run dilewati — yang sebelumnya masih running (overlap=skip)")
			return
		case schedule.OverlapAntre:
			// The queue stops at one. An unbounded queue is a memory leak disguised as a
			// feature: a unit whose every run outlasts its schedule piles up forever, and
			// what piles up can never drain. What is dropped IS REPORTED.
			if t.antre {
				t.sedang.Unlock()
				t.p.record(logbook.Keluar, "drunner: run dibuang — satu sudah mengantre (overlap=queue)")
				return
			}
			t.antre = true
			t.sedang.Unlock()
			t.p.record(logbook.Keluar, "drunner: run mengantre — yang sebelumnya masih running (overlap=queue)")
			return
		}
	}
	t.running++
	t.nomor++
	nomor := t.nomor

	ctxRun, batal := context.WithCancel(s.akar)
	t.batal[nomor] = batal
	t.sedang.Unlock()

	s.wg.Add(1)
	go s.runOne(ctxRun, t, nomor, sebab)
}

func (s *Scheduler) runOne(ctx context.Context, t *scheduled, nomor int, sebab string) {
	defer func() {
		t.sedang.Lock()
		if b, ada := t.batal[nomor]; ada {
			b()
			delete(t.batal, nomor)
		}
		t.running--
		ulang := t.antre && t.running == 0
		t.antre = false
		t.sedang.Unlock()

		// trigger (which raises wg) is called BEFORE Done, so the counter never touches zero
		// in the gap between a finished run and the queued run replacing it.
		if ulang && s.akar.Err() == nil {
			s.trigger(t, "antrean")
		}
		s.wg.Done()
	}()

	slug := t.p.Unit().Slug
	log.Printf("menjalankan %s (run #%d, %s)", slug, nomor, sebab)
	t.p.runOnce(ctx, t.j.Tenggat, sebab)
}

// --- the Watcher side ---

func (p *Watcher) setSchedule(next time.Time) {
	p.mu.Lock()
	p.next = next
	if p.status == Mati || p.status == Disabled {
		p.status = Terjadwal
	}
	p.mu.Unlock()
}

func (p *Watcher) record(al logbook.Stream, pesan string) {
	if p.log != nil {
		p.log.Record(al, pesan)
	}
}

// runOnce runs a unit exactly once and waits for it to finish.
//
// It reuses launch/wait — so logs, process groups and history records behave exactly as they
// do for a service unit — but uses NO restart loop, no backoff, no health, and no crash-loop
// counter. A failed run waits for its next schedule; that is what separates a oneshot from a
// service, and driving it through the same loop would erase the difference quietly.
func (p *Watcher) runOnce(induk context.Context, tenggat time.Duration, sebab string) {
	ctx, batal := context.WithTimeout(induk, tenggat)
	defer batal()

	mulai := time.Now()
	riwayatID, _ := p.store.StartHistory(p.u.Slug)

	pid, cmd, _, err := p.launch()
	if err != nil {
		p.record(logbook.Galat, "drunner: failed menjalankan: "+err.Error())
		if riwayatID != 0 {
			p.store.CloseHistory(riwayatID, -1, "", "failed dijalankan: "+err.Error())
		}
		p.storeResult(mulai, -1, "", "failed dijalankan: "+err.Error())
		return
	}

	p.mu.Lock()
	p.pid, p.mulaiPada, p.status, p.sebab = pid, mulai, Running, "run: "+sebab
	p.mu.Unlock()

	kode, signalFor := p.wait(ctx, pid, cmd)

	catatan := ""
	// The timeout is judged against the PARENT ctx still being alive: if only the run's ctx
	// was cancelled the cause was the timeout; if the parent was cancelled too, the runner
	// is stopping and that is no fault of the unit's.
	if ctx.Err() != nil && induk.Err() == nil {
		catatan = fmt.Sprintf("tenggat %s terlampaui — dihentikan", tenggat)
		p.record(logbook.Galat, "drunner: "+catatan)
	}

	if riwayatID != 0 {
		p.store.CloseHistory(riwayatID, kode, signalFor, catatan)
	}
	p.store.ForgetProcess(p.u.Slug)
	p.storeResult(mulai, kode, signalFor, catatan)
}

func (p *Watcher) storeResult(mulai time.Time, kode int, signalFor, catatan string) {
	p.mu.Lock()
	defer p.mu.Unlock()

	p.pid = 0
	p.hasilRun = &RunResult{
		SelesaiUnix: time.Now().Unix(),
		DurasiDtk:   int64(time.Since(mulai).Seconds()),
		Kode:        kode,
		Sinyal:      signalFor,
		Sebab:       catatan,
	}
	// The status returns to scheduled, NOT dead. "dead" on a oneshot unit reads like a
	// failure, when having finished is its normal state.
	if p.status == Running {
		p.status = Terjadwal
	}
	p.sebab = ""
	if catatan != "" {
		p.sebab = catatan
	}
}
