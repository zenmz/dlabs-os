package supervise

import (
	"context"
	"fmt"
	"os/exec"
	"sync"
	"syscall"
	"time"

	"drunnerd/health"
	"drunnerd/logbook"
	"drunnerd/state"
	"drunnerd/unit"
)

type Status string

const (
	Mati      Status = "dead"      // not running, and no attempt under way
	Build     Status = "starting"  // the process exists, still inside the health grace
	Running   Status = "running"   // the process exists and (if health is set) is healthy
	Berhenti  Status = "stopping"  // being stopped
	CrashLoop Status = "crashloop" // no longer retried: dies too often
	Diamati   Status = "observed"  // found but not yet taken over from launchd
	Broken    Status = "broken"    // its manifest is not valid
	Disabled  Status = "disabled"  // deliberately disabled by the operator, or enabled:false
	Terjadwal Status = "scheduled" // oneshot: waiting for its schedule, not a live process
)

// Watcher supervises one unit.
type Watcher struct {
	mu sync.Mutex

	u     unit.Unit
	store *state.Store
	log   *logbook.UnitLog

	status     Status
	pid        int
	mulaiPada  time.Time
	percobaan  int
	restart    int
	sebab      string
	sehatKata  string
	sehatGagal int

	adopsi *state.Process // filled once before running(), when there is something to adopt

	// mulaiAdopsi = when the adopted process actually started, read from ps. Kept separate
	// from mulaiPada so uptime does not jump back to zero every time the runner itself
	// restarts.
	mulaiAdopsi time.Time

	// hidup marks whether its watching goroutine is running. It is separate from batal
	// because that goroutine can stop BY ITSELF (crashloop, or a restart policy of never)
	// with nobody cancelling it — and were batal used as the marker, a unit that gave up
	// could never be brought back by hand: one broken unit would hold the whole runner
	// hostage until someone rebooted the process.
	hidup   bool
	batal   context.CancelFunc
	selesai chan struct{}

	// next and hasilRun are filled by Scheduler and read by Summary. Watcher computes no
	// schedule of its own — that decision belongs to package schedule, and copying it here
	// would create two places that can disagree.
	next     time.Time
	hasilRun *RunResult

	// paksaRestart is raised by the health check: a unit killed for being stuck has to be
	// brought back even when its restart policy is "never", because what killed it was us,
	// not a failure of its own.
	paksaRestart bool
}

func NewWatcher(u unit.Unit, s *state.Store, l *logbook.UnitLog) *Watcher {
	return &Watcher{u: u, store: s, log: l, status: Mati}
}

func (p *Watcher) Unit() unit.Unit {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.u
}

func (p *Watcher) SetStatus(s Status) {
	p.mu.Lock()
	p.status = s
	p.mu.Unlock()
}

type Summary struct {
	Slug     string      `json:"slug"`
	Origin   unit.Origin `json:"asal"`
	Status   Status      `json:"status"`
	PID      int         `json:"pid,omitempty"`
	SejakDtk int64       `json:"uptime_detik,omitempty"`
	Restart  int         `json:"restart"`
	Sebab    string      `json:"sebab,omitempty"`
	Health   string      `json:"sehat,omitempty"`
	// Managed is reported as a fact in its own right, not inferred from the "observed"
	// status. Readers outside Go (daemon:sync) use it to decide whether they may write a
	// launchd plist for this slug — and inferring it from a status label would mean that
	// label could never change again without breaking the plist writer on the other side.
	Managed     bool              `json:"dikelola"`
	SehatGagal  int               `json:"sehat_gagal,omitempty"`
	Broken      string            `json:"rusak,omitempty"`
	Program     []string          `json:"program"`
	Cwd         string            `json:"cwd"`
	Env         map[string]string `json:"env"`
	Fingerprint string            `json:"sidik"`
	Kind        unit.Kind         `json:"tipe"`
	Manifest    string            `json:"manifest"`

	// An empty Schedule means this unit is not a oneshot. BerikutUnix 0 means scheduled but
	// not yet scheduled for a time — a unit the operator stopped, or one still held back by
	// the plist gate.
	Schedule    string     `json:"jadwal,omitempty"`
	BerikutUnix int64      `json:"berikutnya_unix,omitempty"`
	RunTerakhir *RunResult `json:"run_terakhir,omitempty"`
}

// RunResult is the outcome of one run of a oneshot unit.
type RunResult struct {
	SelesaiUnix int64  `json:"selesai_unix"`
	DurasiDtk   int64  `json:"durasi_detik"`
	Kode        int    `json:"kode"`
	Sinyal      string `json:"signalFor,omitempty"`
	Sebab       string `json:"sebab,omitempty"`
}

func (p *Watcher) Summary() Summary {
	p.mu.Lock()
	defer p.mu.Unlock()

	r := Summary{
		Slug: p.u.Slug, Origin: p.u.Origin, Status: p.status, PID: p.pid,
		Restart: p.restart, Sebab: p.sebab, Health: p.sehatKata, SehatGagal: p.sehatGagal,
		Broken:  p.u.Broken,
		Program: p.u.Program, Cwd: p.u.Cwd, Env: p.u.Env, Fingerprint: p.u.Fingerprint(),
		Kind: p.u.Kind, Manifest: p.u.PathManifest,
		RunTerakhir: p.hasilRun,
	}
	if p.u.Schedule != nil {
		r.Schedule = p.u.Schedule.String()
		if !p.next.IsZero() {
			r.BerikutUnix = p.next.Unix()
		}
	}
	if p.store != nil {
		r.Managed, _ = MayRun(p.store, p.u.Slug)
	}
	if !p.mulaiPada.IsZero() && (p.status == Running || p.status == Build) {
		r.SejakDtk = int64(time.Since(p.mulaiPada).Seconds())
	}
	return r
}

// ReadyForAdoption marks that the recorded process still belongs to this unit, so the first
// round does not spawn a second one.
func (p *Watcher) ReadyForAdoption(pr state.Process) {
	p.mu.Lock()
	p.adopsi = &pr
	p.mu.Unlock()
}

func (p *Watcher) Begin() {
	p.mu.Lock()
	if p.hidup {
		p.mu.Unlock()
		return
	}
	ctx, batal := context.WithCancel(context.Background())
	p.hidup = true
	p.batal = batal
	p.selesai = make(chan struct{})
	selesai := p.selesai
	p.mu.Unlock()

	go p.running(ctx, selesai)
}

// Stop stops the unit and WAITS for its process to actually be gone. That wait is part of
// the contract: a `restart` that spawns before the old one dies fails to bind its port, and
// the symptom reads like a broken daemon.
func (p *Watcher) Stop() {
	p.mu.Lock()
	batal, selesai := p.batal, p.selesai
	p.mu.Unlock()

	if batal == nil || selesai == nil {
		return
	}
	batal()
	<-selesai
}

func (p *Watcher) running(ctx context.Context, selesai chan struct{}) {
	defer func() {
		p.mu.Lock()
		p.hidup = false
		p.batal = nil
		p.mu.Unlock()
		close(selesai)
	}()

	for {
		if ctx.Err() != nil {
			p.set(Mati, 0, "")
			return
		}

		pid, cmd, diadopsi, err := p.launch()
		if err != nil {
			p.log.Record(logbook.Galat, "drunner: failed menjalankan: "+err.Error())
			p.set(Mati, 0, "failed dijalankan: "+err.Error())
			if !p.mayRetry(ctx) {
				return
			}
			continue
		}

		// Adoption is NOT a run. Recording it in the history raises the crash-loop counter
		// every time the runner itself restarts — and a unit that never died at all could
		// be pushed into crashloop by the runner's restlessness rather than by any failure
		// of its own.
		var riwayatID int64
		if !diadopsi {
			riwayatID, _ = p.store.StartHistory(p.u.Slug)
		}
		mulai := time.Now()

		p.mu.Lock()
		if diadopsi && !p.mulaiAdopsi.IsZero() {
			mulai = p.mulaiAdopsi
		}
		p.mulaiAdopsi = time.Time{}
		p.pid, p.mulaiPada, p.sebab = pid, mulai, ""
		p.status = Build
		if diadopsi {
			p.log.Record(logbook.Keluar, fmt.Sprintf("drunner: proses %d diadopsi (runner menyala ulang, unit tidak)", pid))
		}
		p.mu.Unlock()

		ctxProses, hentikanSehat := context.WithCancel(ctx)
		go p.watchHealth(ctxProses, pid, mulai)

		kode, signalFor := p.wait(ctxProses, pid, cmd)
		hentikanSehat()

		umur := time.Since(mulai)
		if riwayatID != 0 {
			p.store.CloseHistory(riwayatID, kode, signalFor, p.currentReason())
		}
		p.store.ForgetProcess(p.u.Slug)

		p.mu.Lock()
		p.pid = 0
		p.restart++
		// The backoff attempt count is reset when the process managed to live a long time.
		// Without this a unit that dies once a month waits 60 seconds on the next death,
		// because its counter never comes back down.
		if umur >= p.u.Backoff.Max {
			p.percobaan = 0
		}
		p.mu.Unlock()

		if ctx.Err() != nil {
			p.set(Mati, 0, "dihentikan")
			return
		}

		if !p.needsRestart(kode, signalFor) {
			p.set(Mati, 0, fmt.Sprintf("selesai dengan kode %d", kode))
			return
		}
		if !p.mayRetry(ctx) {
			return
		}
	}
}

// launch returns the pid of the supervised process — either a fresh spawn, or an adoption
// of one already running.
func (p *Watcher) launch() (pid int, cmd *exec.Cmd, diadopsi bool, err error) {
	p.mu.Lock()
	ad := p.adopsi
	p.adopsi = nil
	u := p.u
	p.mu.Unlock()

	if ad != nil && IsOurs(ad.PID, ad.MulaiPada, ad.ArgvSidik) {
		p.mu.Lock()
		p.mulaiAdopsi = time.Time{}
		if t, ok := StartTime(ad.MulaiPada); ok {
			p.mulaiAdopsi = t
		}
		p.mu.Unlock()
		return ad.PID, nil, true, nil
	}

	cmd, err = Spawn(u.Program, u.Cwd, u.Env, p.log.Out.File(), p.log.Err.File())
	if err != nil {
		return 0, nil, false, err
	}
	pid = cmd.Process.Pid

	// The adoption record is written AFTER the process exists, and its content is read from
	// ps — not from our intent. When ps cannot be read the record is not written at all: an
	// unverifiable record is more dangerous than no record, because it would have the next
	// runner adopt something that may well not be ours.
	if mulai, perintah, e := ProcessInfo(pid); e == nil {
		_ = p.store.RecordProcess(state.Process{
			Slug: u.Slug, PID: pid, MulaiPada: mulai, ArgvSidik: ArgvFingerprint(perintah),
		})
	}
	return pid, cmd, false, nil
}

// wait waits for a process to end. A spawned process is awaited through Wait; an ADOPTED
// one cannot be — after a runner restart it is no longer our child, it was inherited by
// launchd. For that one the only way is to poll for its existence repeatedly, and that is
// stated rather than disguised.
func (p *Watcher) wait(ctx context.Context, pid int, cmd *exec.Cmd) (kode int, signalFor string) {
	selesai := make(chan struct{})
	var status syscall.WaitStatus

	go func() {
		defer close(selesai)
		if cmd != nil {
			err := cmd.Wait()
			if ee, ok := err.(*exec.ExitError); ok {
				if ws, ok := ee.Sys().(syscall.WaitStatus); ok {
					status = ws
				}
			}
			return
		}
		for {
			if !Alive(pid) {
				return
			}
			select {
			case <-time.After(time.Second):
			case <-ctx.Done():
				return
			}
		}
	}()

	select {
	case <-selesai:
	case <-ctx.Done():
		dipaksa := StopProcess(pid, p.u.SinyalStop, p.u.TenggatStop)
		if dipaksa {
			p.log.Record(logbook.Galat, fmt.Sprintf(
				"drunner: %s tak berhenti dalam %s sesudah %v — dinaikkan ke SIGKILL",
				p.u.Slug, p.u.TenggatStop, p.u.SinyalStop))
		}
		<-selesai
	}

	if status.Signaled() {
		return -1, status.Signal().String()
	}
	return status.ExitStatus(), ""
}

func (p *Watcher) needsRestart(kode int, signalFor string) bool {
	p.mu.Lock()
	paksa := p.paksaRestart
	p.paksaRestart = false
	kebijakan := p.u.Restart
	p.mu.Unlock()

	if paksa {
		return true
	}
	switch kebijakan {
	case unit.RestartSelalu:
		return true
	case unit.RestartTidak:
		return false
	default: // on-failure
		return kode != 0 || signalFor != ""
	}
}

// mayRetry enforces the crash-loop limit and then waits out the backoff. Returns false when
// the unit should stop being retried.
//
// launchd restarts forever without telling anyone; a permanently broken unit there looks the
// same as a healthy one, because both are "in the list". Here it stops, and the stopping has
// a name.
func (p *Watcher) mayRetry(ctx context.Context) bool {
	p.mu.Lock()
	u := p.u
	p.percobaan++
	percobaan := p.percobaan
	p.mu.Unlock()

	n, err := p.store.RestartsSince(u.Slug, time.Now().Add(-u.CrashLoop.Jendela))
	if err == nil && n >= u.CrashLoop.Restart {
		pesan := fmt.Sprintf("%d kali dijalankan dalam %s — berhenti dicoba (crashloop). Perbaiki lalu: drunnerd start %s",
			n, u.CrashLoop.Jendela, u.Slug)
		p.log.Record(logbook.Galat, "drunner: "+pesan)
		p.set(CrashLoop, 0, pesan)
		return false
	}

	jeda := u.Backoff.Delay(percobaan - 1)
	select {
	case <-time.After(jeda):
		return ctx.Err() == nil
	case <-ctx.Done():
		p.set(Mati, 0, "dihentikan")
		return false
	}
}

func (p *Watcher) watchHealth(ctx context.Context, pid int, mulai time.Time) {
	p.mu.Lock()
	s := p.u.Health
	slug := p.u.Slug
	p.mu.Unlock()

	if s == nil {
		// Without a health check a unit counts as running as soon as its process exists.
		// That is exactly what launchd guarantees today — no more.
		p.promoteToRunning("")
		return
	}

	select {
	case <-time.After(s.Tenggang):
	case <-ctx.Done():
		return
	}

	pen := &health.Scorer{Interval: s.Interval, Tenggat: s.Tenggat, Ambang: s.Ambang}
	// Normalised the same way as in Scorer, so the number reported to the log and to /units
	// never reads "1/0".
	ambang := s.Ambang
	if ambang < 1 {
		ambang = 1
	}

	// probeLalu uses the WALL CLOCK: Round(0) strips the monotonic reading from BOTH ends of
	// the subtraction. Without that, Sub takes the monotonic path and a clock jump — the one
	// thing being looked for here — is never visible.
	var probeLalu time.Time

	t := time.NewTicker(s.Interval)
	defer t.Stop()
	for {
		awal := time.Now().Round(0)
		err := health.Check(ctx, s)
		akhir := time.Now().Round(0)
		if ctx.Err() != nil {
			return
		}

		j := health.Delay{LamaProbe: akhir.Sub(awal)}
		if !probeLalu.IsZero() {
			j.AntarProbe = awal.Sub(probeLalu)
		}
		probeLalu = awal

		aksi, n, alasan := pen.Value(err != nil, j)

		switch aksi {
		case health.AksiSehat:
			p.mu.Lock()
			pulihDari := p.sehatGagal
			p.sehatGagal = 0
			p.mu.Unlock()
			// A recovery is logged because it is the only trace left once sehatKata
			// returns to "ok" — without it there is no way to prove a sub-threshold
			// failure ever actually happened.
			if pulihDari > 0 {
				p.log.Record(logbook.Galat, fmt.Sprintf(
					"drunner: health %s pulih sesudah %d kegagalan berturut", slug, pulihDari))
			}
			p.promoteToRunning("ok")

		case health.AksiBelumCukup:
			p.mu.Lock()
			p.sehatKata = fmt.Sprintf("failed %d/%d: %v", n, ambang, err)
			p.sehatGagal = n
			p.mu.Unlock()
			// Only the first failure of each streak is logged: an on_fail:report unit that
			// is permanently stuck never stops failing, and logging every probe would
			// drown its unit log.
			if n == 1 {
				p.log.Record(logbook.Galat, fmt.Sprintf(
					"drunner: health %s failed (%v) — 1/%d, unit dibiarkan running",
					slug, err, ambang))
			}

		case health.AksiAbaikan:
			p.log.Record(logbook.Galat, fmt.Sprintf(
				"drunner: health %s DILEWATI: %s — proses atau mesin tampak baru saja beku; "+
					"rentetan dinolkan dan tenggang %s dipasang ulang", slug, alasan, s.Tenggang))
			p.mu.Lock()
			p.sehatKata = "dilewati: " + alasan
			p.sehatGagal = 0
			p.mu.Unlock()

			select {
			case <-time.After(s.Tenggang):
			case <-ctx.Done():
				return
			}
			// Three steps, all three required and not one of them raising an error if
			// forgotten: the ticks piled up during the freeze are drained (otherwise
			// probes fire instantly after the grace), the ticker is reset, and probeLalu
			// is moved forward (otherwise the next probe sees a second false jump of the
			// same size).
			select {
			case <-t.C:
			default:
			}
			t.Reset(s.Interval)
			probeLalu = time.Now().Round(0)
			continue

		case health.AksiTindak:
			if s.OnFailure != unit.GagalRestart {
				p.mu.Lock()
				p.sehatKata = fmt.Sprintf("failed %d/%d: %v", n, ambang, err)
				p.sehatGagal = n
				p.mu.Unlock()
				break
			}
			// The gap between probes is logged too so the next incident can be told apart
			// at a glance: a genuinely stuck daemon shows a gap matching its schedule, a
			// frozen machine does not.
			p.log.Record(logbook.Galat, fmt.Sprintf(
				"drunner: health %s failed %dx berturut (%v) padahal proses %d masih hidup — "+
					"dihentikan untuk dijalankan ulang; jarak antar-probe %s",
				slug, n, err, pid, j.AntarProbe.Round(time.Millisecond)))
			p.mu.Lock()
			p.paksaRestart = true
			p.sebab = fmt.Sprintf("health failed %dx berturut: %v", n, err)
			p.sehatGagal = n
			p.mu.Unlock()
			StopProcess(pid, p.u.SinyalStop, p.u.TenggatStop)
			return
		}

		select {
		case <-t.C:
		case <-ctx.Done():
			return
		}
	}
}

func (p *Watcher) promoteToRunning(sehatKata string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.status == Build || p.status == Running {
		p.status = Running
		if sehatKata != "" {
			p.sehatKata = sehatKata
		}
	}
}

func (p *Watcher) set(s Status, pid int, sebab string) {
	p.mu.Lock()
	p.status, p.pid, p.sebab = s, pid, sebab
	p.mu.Unlock()
}

func (p *Watcher) currentReason() string {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.sebab
}
