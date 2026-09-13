package supervise

import (
	"context"
	"fmt"
	"log"
	"path/filepath"
	"sort"
	"sync"
	"time"

	"drunnerd/build"
	"drunnerd/discovery"
	"drunnerd/logbook"
	"drunnerd/ordering"
	"drunnerd/state"
	"drunnerd/unit"
)

// Runner holds every unit and keeps the real state equal to the state the manifests
// declare.
type Runner struct {
	mu sync.Mutex

	// muatMu serialises LoadFrom against itself. Reconciliation runs OUTSIDE mu (it stops
	// and starts processes, and holding mu throughout would freeze the whole API), so two
	// overlapping loads build two watcher maps from the same `lama`; the last one wins and
	// its rival's watchers leak — live processes nobody watches any more, with no error
	// mentioning them.
	muatMu sync.Mutex

	akar   string
	dirLog string
	store  *state.Store
	siaran *logbook.Broadcast

	pengawas map[string]*Watcher
	log      map[string]*logbook.UnitLog
	temuan   discovery.Result
	hilang   map[string][]string

	// capTerpasang is the discovery stamp last actually installed, from whichever path —
	// the scanner or POST /reload. A scanner relying on its own record would reload once
	// more a few seconds after every `daemon:sync`, because a change already installed over
	// HTTP still looks new to it.
	capTerpasang string

	// hidup marks that StartAll has happened. Before that LoadFrom starts nothing: the boot
	// path deliberately loads first, adopts the processes that survived, and only then
	// starts the rest in requires order. Starting units from inside the first load would
	// get ahead of adoption — and bring up a second copy of a process that is in fact still
	// alive.
	hidup bool

	// penjadwal holds the oneshot units. It is separate from the watcher map because the
	// question differs: a watcher answers "is this process still alive", a scheduler answers
	// "when is the next one".
	penjadwal *Scheduler
}

func NewRunner(ctx context.Context, akar, dirLog string, s *state.Store, siaran *logbook.Broadcast) *Runner {
	return &Runner{
		akar: akar, dirLog: dirLog, store: s, siaran: siaran,
		pengawas:  map[string]*Watcher{},
		log:       map[string]*logbook.UnitLog{},
		penjadwal: NewScheduler(ctx),
	}
}

func (r *Runner) Scheduler() *Scheduler { return r.penjadwal }

func (r *Runner) Broadcast() *logbook.Broadcast { return r.siaran }

// Load rediscovers the units from disk and then reconciles the watchers.
func (r *Runner) Load(ctx context.Context) error {
	temuan, err := discovery.Discover(r.akar)
	if err != nil {
		return err
	}
	r.LoadFrom(ctx, temuan)
	return nil
}

// LoadFrom reconciles the watchers against an ALREADY-READ discovery result — WITHOUT
// touching processes whose units did not change.
//
// The discovery comes in as an argument rather than being read here, because the periodic
// scanner already holds it to compute the stamp. Re-reading it is not merely duplicate work:
// between the scanner's read and this one there is a window in which the manifests can
// change again, and what then gets installed is not what was judged fit.
//
// The comparison is the normalised fingerprint (argv+cwd+env), not the file mtime: editing a
// manifest description or tidying whitespace must not restart seven daemons at once.
func (r *Runner) LoadFrom(ctx context.Context, temuan discovery.Result) {
	r.muatMu.Lock()
	defer r.muatMu.Unlock()

	pesanan, hilang, errUrut := ordering.Order(temuan.Valid())
	if errUrut != nil {
		// A requires cycle does NOT stop the runner: units not involved still have to be
		// served. It is reported, and the ones involved are not started.
		log.Printf("PERINGATAN: %v", errUrut)
	}

	r.mu.Lock()
	r.temuan = temuan
	r.hilang = hilang
	lama := r.pengawas
	hidup := r.hidup
	r.mu.Unlock()

	baru := map[string]*Watcher{}
	perluMulai := map[string]bool{}

	for _, u := range temuan.Unit {
		p, ada := lama[u.Slug]
		if !ada {
			l, err := r.unitLog(u)
			if err != nil {
				log.Printf("PERINGATAN: log %s: %v", u.Slug, err)
				continue
			}
			l.Watch(u.Log.UkuranMaks, u.Log.Simpan)
			p = NewWatcher(u, r.store, l)
			baru[u.Slug] = p
			// A newly appeared unit MUST be started here. Merely registering it means a
			// freshly installed package occupies one row in /units and never comes up
			// until somebody restarts the runner — without a single error, and without
			// anything connecting that silent daemon to the install.
			perluMulai[u.Slug] = true
			continue
		}

		baru[u.Slug] = p
		if p.Unit().Fingerprint() == u.Fingerprint() && p.Unit().Broken == u.Broken {
			// Policy outside the fingerprint (restart, health, log rotation) is still
			// updated — it takes effect on the next round without interrupting a process
			// that is currently healthy.
			p.mu.Lock()
			p.u = u
			p.mu.Unlock()
			continue
		}

		p.Stop()
		// The old schedule is released BEFORE its unit is swapped: a run in progress uses
		// the old argv, and leaving it means a replaced manifest is still running a program
		// that is no longer declared.
		r.penjadwal.Release(u.Slug)
		p.mu.Lock()
		p.u = u
		p.mu.Unlock()
		// What decides whether this unit may come up is startOne, and startOne alone.
		// Inferring it from the status observed before Stop is a SECOND reading of the same
		// question, and that reading is wrong in precisely the case that matters most: a
		// unit whose manifest was briefly broken carries status `broken` rather than
		// `running`, so a repaired manifest never brings it back.
		perluMulai[u.Slug] = true
	}

	// A unit that has vanished from the manifests is stopped — but its artefacts are NOT
	// removed. Dismantling files on the grounds of "its manifest did not parse today" is
	// exactly the failure that let one mistyped comma in PHP sweep away a healthy daemon.
	for slug, p := range lama {
		if _, masih := baru[slug]; masih {
			continue
		}
		log.Printf("unit %s hilang dari manifest — dihentikan (artefak tak disentuh)", slug)
		r.penjadwal.Release(slug)
		p.Stop()
		r.closeLog(slug)
	}

	r.mu.Lock()
	r.pengawas = baru
	r.capTerpasang = discovery.Stamp(temuan)
	r.mu.Unlock()

	if !hidup {
		// Boot: StartAll is what starts things, after adoption.
		return
	}

	// The requires order applies here too. Two packages installed at once that depend on
	// each other come up in the wrong order if map iteration order is what gets used.
	for _, slug := range pesanan {
		if perluMulai[slug] {
			delete(perluMulai, slug)
			if p, ada := baru[slug]; ada {
				r.startOne(ctx, p)
			}
		}
	}
	// The rest: broken units, and units left out of the order because they are caught in a
	// requires cycle. Still serviced so their status carries a readable reason rather than
	// being left blank.
	for _, slug := range slugOrder(perluMulai) {
		if p, ada := baru[slug]; ada {
			r.startOne(ctx, p)
		}
	}
}

// Scan re-reads the manifests periodically and installs the changes itself, without waiting
// for anyone to call reload.
//
// Why polling rather than fsnotify: what has to be detected is not only a changed file but a
// NEWLY APPEARED PACKAGE DIRECTORY — `plugin:install` creates plugins/Whatever/ together
// with its manifest, and a watcher holding only a list of files that already exist would
// never see it. That would demand watching every parent directory too, one fd per directory
// under macOS kqueue, to save five globs and a dozen small JSON files every few seconds. The
// price is not worth it, and the dependency is real.
//
// jeda <= 0 disables the scanner entirely.
func (r *Runner) Scan(ctx context.Context, jeda time.Duration) {
	if jeda <= 0 {
		log.Printf("pemindai manifest dimatikan — perubahan hanya berlaku lewat reload")
		return
	}

	// The current state was already installed by the boot path. Without this the scanner's
	// first read looks like a change and every unit is reinstalled a few seconds after the
	// runner comes up.
	var penentu discovery.Decider
	penentu.Install(r.currentStamp())

	t := time.NewTicker(jeda)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			temuan, err := discovery.Discover(r.akar)
			if err != nil {
				log.Printf("PERINGATAN: pemindai manifest: %v", err)
				continue
			}
			cap := discovery.Stamp(temuan)
			if cap == r.currentStamp() {
				// Already installed — through an HTTP reload, say. Accepted without the
				// wait: requiring it to "settle" first only delays acknowledging a state
				// that is already in force.
				penentu.Install(cap)
				continue
			}
			if !penentu.Value(cap) {
				// Logged, not swallowed. From outside, this hold-back has the same shape
				// as "the scanner is not working", and without this line there is no way
				// to tell the two apart — including for a script trying to prove it.
				log.Printf("perubahan manifest ditahan — menunggu pembacaan kedua")
				continue
			}
			log.Printf("manifest berubah — memuat ulang")
			r.LoadFrom(ctx, temuan)
		}
	}
}

func (r *Runner) currentStamp() string {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.capTerpasang
}

func (r *Runner) unitLog(u unit.Unit) (*logbook.UnitLog, error) {
	r.mu.Lock()
	l, ada := r.log[u.Slug]
	r.mu.Unlock()
	if ada {
		return l, nil
	}
	l, err := logbook.Open(r.dirLog, u.Slug, r.siaran)
	if err != nil {
		return nil, err
	}
	r.mu.Lock()
	// Loads are already serialised by muatMu, but the same map is read by the API in
	// another goroutine: writing it without mu is a data race that stays invisible until
	// the scanner calls it hundreds of times a day.
	if lama, ada := r.log[u.Slug]; ada {
		r.mu.Unlock()
		l.CloseAll()
		return lama, nil
	}
	r.log[u.Slug] = l
	r.mu.Unlock()
	return l, nil
}

func (r *Runner) closeLog(slug string) {
	r.mu.Lock()
	l, ada := r.log[slug]
	if ada {
		delete(r.log, slug)
	}
	r.mu.Unlock()
	if ada {
		l.CloseAll()
	}
}

// slugOrder returns the map keys in a stable order. Go's map iteration order is random, and
// units started in a random order are units that sometimes come up before what they need.
func slugOrder(m map[string]bool) []string {
	out := make([]string, 0, len(m))
	for k := range m {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}

// RemainingAdoptions matches process records against processes that are genuinely alive,
// and marks the matches so they are not spawned again.
//
// This is what makes `kill -9 drunnerd` not a catastrophe: launchd brings the runner back,
// and the seven daemons beneath it are neither killed nor duplicated.
func (r *Runner) RemainingAdoptions() (diadopsi []string, dilupakan []string) {
	catatan, err := r.store.AllProcesses()
	if err != nil {
		log.Printf("PERINGATAN: baca catatan proses: %v", err)
		return nil, nil
	}

	r.mu.Lock()
	pengawas := r.pengawas
	r.mu.Unlock()

	for _, c := range catatan {
		p, ada := pengawas[c.Slug]
		// Scheduled runs are NOT adopted. Adoption only makes sense for processes that are
		// meant to stay alive; a oneshot run that survived the runner's death would be
		// picked up by the NEXT run's launch() — and that next run would then "run" without
		// ever starting anything, apply its own timeout to someone else's process, and
		// finish with the exit code of something it never began. The record is discarded;
		// the process, as always, is left alone.
		if ada && p.Unit().Kind == unit.TipeOneshot {
			_ = r.store.ForgetProcess(c.Slug)
			dilupakan = append(dilupakan, c.Slug+" (run scheduled, tak diadopsi)")
			continue
		}
		if !ada || !IsOurs(c.PID, c.MulaiPada, c.ArgvSidik) {
			// A PID that fails verification is NOT killed. The system recycles PID
			// numbers; whoever occupies it now could be anyone.
			_ = r.store.ForgetProcess(c.Slug)
			dilupakan = append(dilupakan, c.Slug)
			continue
		}
		p.ReadyForAdoption(c)
		diadopsi = append(diadopsi, c.Slug)
	}
	sort.Strings(diadopsi)
	sort.Strings(dilupakan)
	return diadopsi, dilupakan
}

// StartAll starts the units already taken over, in requires order.
func (r *Runner) StartAll(ctx context.Context) {
	r.mu.Lock()
	temuan := r.temuan
	pengawas := r.pengawas
	r.mu.Unlock()

	pesanan, _, err := ordering.Order(temuan.Valid())
	if err != nil {
		log.Printf("PERINGATAN: %v — unit dijalankan menurut abjad", err)
		for slug := range pengawas {
			pesanan = append(pesanan, slug)
		}
		sort.Strings(pesanan)
	}

	for _, slug := range pesanan {
		p, ada := pengawas[slug]
		if !ada {
			continue
		}
		r.startOne(ctx, p)
	}

	// Broken units and units not yet taken over still get a status so they appear in the
	// list with a readable reason.
	for _, p := range pengawas {
		if p.Summary().Status == Mati {
			r.markNotRunning(p)
		}
	}

	// From this point on a subsequent load may start newly appeared units itself. Not
	// before: adoption runs between the first load and this call, and a unit started any
	// earlier is a second copy of a process that is still alive.
	r.mu.Lock()
	r.hidup = true
	r.mu.Unlock()
}

func (r *Runner) startOne(ctx context.Context, p *Watcher) {
	u := p.Unit()

	if !u.Valid() {
		p.SetStatus(Broken)
		return
	}
	if boleh, sebab := r.mayRun(u.Slug); !boleh {
		p.set(Diamati, 0, sebab)
		return
	}
	if !u.Aktif {
		p.SetStatus(Disabled)
		return
	}
	if mati, _ := r.store.Disabled(u.Slug); mati {
		p.SetStatus(Disabled)
		return
	}
	if u.Kind == unit.TipeOneshot {
		// The build still runs: a oneshot unit may have artefacts just like a service unit,
		// and deferring it to the first firing means build failures surface hours after the
		// manifest was installed.
		if hasil, err := build.Build(ctx, r.akar, u, false); err != nil {
			p.set(Mati, 0, "build failed: "+err.Error())
			if l, ada := r.UnitLogs(u.Slug); ada {
				l.Record(logbook.Galat, "drunner: "+err.Error())
			}
			return
		} else if hasil.Dijalankan {
			log.Printf("%s: build dijalankan", u.Slug)
		}
		r.penjadwal.Register(p, *u.Schedule)
		log.Printf("menjadwalkan %s (%s)", u.Slug, u.Schedule)
		return
	}

	if hasil, err := build.Build(ctx, r.akar, u, false); err != nil {
		p.set(Mati, 0, "build failed: "+err.Error())
		if l, ada := r.log[u.Slug]; ada {
			l.Record(logbook.Galat, "drunner: "+err.Error())
		}
		return
	} else if hasil.Dijalankan {
		log.Printf("%s: build dijalankan", u.Slug)
	}

	// Recorded before the spawn, and for EVERY unit. Previously the only trace on the
	// runner's stdout was the "build ran" line, which never appears for a unit with no build
	// steps — so the units people question most often (units.d dropins) were precisely the
	// ones leaving the least trace.
	log.Printf("menjalankan %s", u.Slug)
	p.Begin()
}

// mayRun applies the runner's default rule: a unit that is found IS RUN, unless some other
// party still has authority to run it.
//
// The default is deliberately "run", not "wait for a command". A package already carries its
// own setup in its manifest; demanding one manual step after every install means daemons
// that never come up and nobody knows why.
//
// Two things can hold it back, and both must be distinguishable from "not yet decided":
//
//  1. a launchd plist for that slug still exists — launchd will run it itself at the next
//     login, and two processes fighting over one port produce no error, only a daemon
//     behaving strangely.
//  2. the operator has released it through `kembalikan` (recorded as managed = 0).
func (r *Runner) mayRun(slug string) (bool, string) {
	return MayRun(r.store, slug)
}

// MayRun is used by TWO parties and has to answer the same for both: the runner (is this
// unit started) and the /units report (does the runner have authority over this unit). Were
// the two to use different answers, `daemon:sync` would think a unit the runner is running
// is still free and write a plist for it — and on the next reload the runner sees that plist
// and stops running it. The daemon dies, and there is not a single error.
func MayRun(st *state.Store, slug string) (bool, string) {
	kelola, tercatat, _ := st.ManagedRecorded(slug)
	if tercatat && !kelola {
		return false, "dilepas dari runner (`drunnerd ambil-alih " + slug + "` untuk mengambilnya lagi)"
	}
	if !tercatat && PlistExists(slug) {
		return false, "masih dipegang launchd (`drunnerd ambil-alih " + slug + "` untuk memindahkannya)"
	}
	return true, ""
}

func (r *Runner) markNotRunning(p *Watcher) {
	u := p.Unit()
	switch {
	case !u.Valid():
		p.SetStatus(Broken)
	default:
		if boleh, sebab := r.mayRun(u.Slug); !boleh {
			p.set(Diamati, 0, sebab)
		}
	}
}

// StopAll stops in the REVERSE of the start order.
func (r *Runner) StopAll() {
	r.mu.Lock()
	temuan := r.temuan
	pengawas := r.pengawas
	r.mu.Unlock()

	pesanan, _, err := ordering.Order(temuan.Valid())
	if err != nil {
		for slug := range pengawas {
			pesanan = append(pesanan, slug)
		}
		sort.Strings(pesanan)
	}

	var wg sync.WaitGroup
	for _, slug := range ordering.Reverse(pesanan) {
		p, ada := pengawas[slug]
		if !ada {
			continue
		}
		wg.Add(1)
		go func(p *Watcher) { defer wg.Done(); p.Stop() }(p)
	}
	wg.Wait()

	// A scheduled run has no watcher goroutine, so the p.Stop() above never touches it.
	// Waiting for it here is what makes the promise "the runner stops cleanly = all its
	// units stop with it" true: without this the parent process exits while a run in
	// progress stays alive, unwatched.
	r.penjadwal.WaitDone()
}

// --- per-unit operations ---

func (r *Runner) Watcher(slug string) (*Watcher, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	p, ada := r.pengawas[slug]
	return p, ada
}

func (r *Runner) All() []Summary {
	r.mu.Lock()
	daftar := make([]*Watcher, 0, len(r.pengawas))
	for _, p := range r.pengawas {
		daftar = append(daftar, p)
	}
	r.mu.Unlock()

	out := make([]Summary, 0, len(daftar))
	for _, p := range daftar {
		out = append(out, p.Summary())
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Slug < out[j].Slug })
	return out
}

func (r *Runner) Found() discovery.Result {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.temuan
}

func (r *Runner) Missing() map[string][]string {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.hilang
}

func (r *Runner) UnitLogs(slug string) (*logbook.UnitLog, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	l, ada := r.log[slug]
	return l, ada
}

func (r *Runner) Start(ctx context.Context, slug string) error {
	p, ada := r.Watcher(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if err := r.store.SetDisabled(slug, false); err != nil {
		return err
	}
	r.startOne(ctx, p)
	return nil
}

func (r *Runner) Stop(slug string) error {
	p, ada := r.Watcher(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if err := r.store.SetDisabled(slug, true); err != nil {
		return err
	}
	// A oneshot unit has no watcher goroutine, so p.Stop() alone stops nothing on it: what
	// has to be withdrawn is its schedule and any run in progress. Without this `stop`
	// answers ok and the unit keeps firing every tick — with not one error alongside it.
	r.penjadwal.Release(slug)
	p.Stop()
	p.SetStatus(Disabled)
	return nil
}

// Spawn triggers one run of a oneshot unit outside its schedule. It rejects a unit that is
// not scheduled rather than staying quiet: a service unit asked to "run" is almost certainly
// a typo for "restart", and silently performing a restart under another command's name is an
// expensive surprise.
func (r *Runner) Spawn(slug string) error {
	if _, ada := r.Watcher(slug); !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if mati, _ := r.store.Disabled(slug); mati {
		return fmt.Errorf("unit %q sedang dimatikan — `drunnerd start %s` dulu", slug, slug)
	}
	return r.penjadwal.Now(slug)
}

// RunSummary is the wire form of one history row. Its time is unix seconds, like the rest of
// the API — not RFC3339 — so a reader on the other side need not parse two different date
// formats coming from one and the same daemon.
type RunSummary struct {
	MulaiUnix   int64  `json:"mulai_unix"`
	SelesaiUnix int64  `json:"selesai_unix,omitempty"`
	DurasiDtk   int64  `json:"durasi_detik,omitempty"`
	Kode        *int   `json:"kode,omitempty"`
	Sinyal      string `json:"signalFor,omitempty"`
	Sebab       string `json:"sebab,omitempty"`
}

func (r *Runner) History(slug string, batas int) ([]RunSummary, error) {
	daftar, err := r.store.LastHistory(slug, batas)
	if err != nil {
		return nil, err
	}
	out := make([]RunSummary, 0, len(daftar))
	for _, x := range daftar {
		b := RunSummary{MulaiUnix: x.MulaiPada.Unix(), Kode: x.ExitCode, Sinyal: x.Sinyal, Sebab: x.Sebab}
		if x.Selesai != nil {
			b.SelesaiUnix = x.Selesai.Unix()
			b.DurasiDtk = int64(x.Selesai.Sub(x.MulaiPada).Seconds())
		}
		out = append(out, b)
	}
	return out, nil
}

func (r *Runner) Restart(ctx context.Context, slug string) error {
	p, ada := r.Watcher(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	p.Stop()
	if err := r.store.SetDisabled(slug, false); err != nil {
		return err
	}
	r.startOne(ctx, p)
	return nil
}

func (r *Runner) LogDir() string { return r.dirLog }

func DefaultLogDir(akar string) string { return filepath.Join(akar, "storage", "logs", "drunner") }
