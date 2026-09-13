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
	Mati      Status = "mati"      // tak running, dan tak sedang diusahakan
	Build     Status = "bangun"    // proses ada, masih dalam tenggang health
	Running   Status = "running"   // proses ada dan (kalau ada health) sehat
	Berhenti  Status = "berhenti"  // sedang dihentikan
	CrashLoop Status = "crashloop" // berhenti dicoba: terlalu sering mati
	Diamati   Status = "diamati"   // ditemukan tapi belum diambil alih dari launchd
	Broken    Status = "rusak"     // manifestnya tak sah
	Disabled  Status = "dimatikan" // sengaja dimatikan operator atau enabled:false
	Terjadwal Status = "scheduled" // oneshot: menunggu jadwalnya, bukan proses yang hidup
)

// Watcher mengawasi satu unit.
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

	adopsi *state.Process // diisi sekali sebelum running(), kalau ada yang bisa diadopsi

	// mulaiAdopsi = clock proses yang diadopsi benar-benar menyala, dibaca dari
	// ps. Terpisah dari mulaiPada supaya uptime tak melompat balik ke nol tiap
	// kali runner-nya sendiri restart.
	mulaiAdopsi time.Time

	// hidup menandai apakah goroutine pengawasnya sedang berjalan. Ia terpisah
	// dari batal karena goroutine itu bisa berhenti SENDIRI (crashloop, atau
	// kebijakan restart never) tanpa ada yang membatalkannya — dan kalau
	// batal dipakai sebagai penanda, unit yang menyerah tak akan pernah bisa
	// dihidupkan lagi dengan tangan: satu unit rusak menyandera seluruh runner
	// sampai ada yang me-reboot prosesnya.
	hidup   bool
	batal   context.CancelFunc
	selesai chan struct{}

	// next dan hasilRun diisi Scheduler, dibaca Summary. Watcher tidak
	// menghitung jadwal sendiri — keputusan itu milik paket jadwal, dan
	// menyalinnya ke sini berarti dua tempat yang bisa berbeda pendapat.
	next     time.Time
	hasilRun *RunResult

	// paksaRestart dinaikkan oleh health check: unit yang dibunuh karena buntu
	// harus dihidupkan lagi walau kebijakan restart-nya "never", sebab yang
	// membunuhnya adalah kita, bukan kegagalannya sendiri.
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
	// Managed dilaporkan sebagai fakta tersendiri, bukan disimpulkan dari
	// status "diamati". Pembaca di luar Go (daemon:sync) memakainya untuk
	// memutuskan apakah boleh menulis plist launchd untuk slug ini — dan
	// menyimpulkannya dari label status berarti label itu tak boleh berubah
	// lagi selamanya tanpa membongkar penulis plist di sisi lain.
	Managed     bool              `json:"dikelola"`
	SehatGagal  int               `json:"sehat_gagal,omitempty"`
	Broken      string            `json:"rusak,omitempty"`
	Program     []string          `json:"program"`
	Cwd         string            `json:"cwd"`
	Env         map[string]string `json:"env"`
	Fingerprint string            `json:"sidik"`
	Kind        unit.Kind         `json:"tipe"`
	Manifest    string            `json:"manifest"`

	// Schedule kosong berarti unit ini bukan oneshot. BerikutUnix 0 berarti
	// scheduled tapi belum dijadwalkan — unit yang dihentikan operator, atau
	// yang masih ditahan gerbang plist.
	Schedule    string     `json:"jadwal,omitempty"`
	BerikutUnix int64      `json:"berikutnya_unix,omitempty"`
	RunTerakhir *RunResult `json:"run_terakhir,omitempty"`
}

// RunResult adalah hasil satu penjalanan unit oneshot.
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

// ReadyForAdoption menandai bahwa proses yang tercatat masih milik unit ini, sehingga
// putaran pertama tidak men-spawn proses kedua.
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

// Stop menghentikan unit dan MENUNGGU prosesnya benar-benar hilang. Menunggu
// itu bagian dari kontraknya: `restart` yang men-spawn sebelum yang lama mati
// akan failed bind port, dan gejalanya terbaca seperti daemon yang rusak.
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

		// Adopsi BUKAN penjalanan. Mencatatnya di riwayat membuat penghitung
		// crash-loop naik tiap kali runner-nya sendiri restart — dan unit yang
		// tak pernah mati sekalipun bisa didorong ke crashloop oleh kegelisahan
		// runner, bukan oleh kegagalannya sendiri.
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
		// Percobaan backoff di-reset kalau proses sempat hidup lama. Tanpa ini,
		// unit yang mati sekali sebulan akan menunggu 60 detik pada kematian
		// berikutnya karena penghitungnya tak pernah turun.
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

// launch mengembalikan pid proses yang diawasi — hasil spawn baru, atau hasil
// adopsi proses yang sudah running.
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

	// Catatan adopsi ditulis SESUDAH proses ada, dan isinya dibaca dari ps —
	// bukan dari niat kita. Kalau ps tak bisa dibaca, catatannya tidak ditulis
	// sama sekali: catatan yang tak bisa diverifikasi lebih berbahaya daripada
	// tak ada catatan, karena ia akan membuat runner berikutnya mengadopsi
	// sesuatu yang belum tentu milik kita.
	if mulai, perintah, e := ProcessInfo(pid); e == nil {
		_ = p.store.RecordProcess(state.Process{
			Slug: u.Slug, PID: pid, MulaiPada: mulai, ArgvSidik: ArgvFingerprint(perintah),
		})
	}
	return pid, cmd, false, nil
}

// wait menanti proses berakhir. Process hasil spawn ditunggu lewat Wait;
// proses yang DIADOPSI tak bisa — ia bukan anak kita lagi setelah runner
// restart, ia diwarisi launchd. Untuk yang itu satu-satunya cara adalah
// menanyai keberadaannya berulang, dan itu dinyatakan, bukan disamarkan.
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

// mayRetry menegakkan batas crash-loop lalu menunggu backoff. Mengembalikan
// false kalau unit harus berhenti dicoba.
//
// launchd merestart selamanya tanpa memberi tahu siapa pun; unit yang rusak
// permanen di sana terlihat sama dengan unit yang sehat, karena keduanya
// "ada di daftar". Di sini ia berhenti, dan berhentinya punya nama.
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
		// Tanpa health check, unit dianggap running begitu prosesnya ada. Itu
		// persis yang dijamin launchd hari ini — tak lebih.
		p.promoteToRunning("")
		return
	}

	select {
	case <-time.After(s.Tenggang):
	case <-ctx.Done():
		return
	}

	pen := &health.Scorer{Interval: s.Interval, Tenggat: s.Tenggat, Ambang: s.Ambang}
	// Dinormalisasi sama seperti di Scorer, supaya angka yang dilaporkan ke
	// log dan ke /units tak pernah berbunyi "1/0".
	ambang := s.Ambang
	if ambang < 1 {
		ambang = 1
	}

	// probeLalu memakai JAM DINDING: Round(0) melucuti pembacaan monotonik di
	// KEDUA ujung pengurangan. Tanpa itu, Sub memakai jalur monotonik dan
	// lompatan clock — satu-satunya hal yang sedang dicari di sini — tak pernah
	// terlihat.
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
			// Pemulihan dicatat karena ia satu-satunya jejak yang tersisa
			// sesudah sehatKata kembali ke "ok" — tanpanya, tak ada cara
			// membuktikan kegagalan sub-ambang pernah benar-benar terjadi.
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
			// Hanya kegagalan pertama tiap rentetan yang dicatat: unit
			// on_fail:report yang buntu permanen tak pernah berhenti failed,
			// dan mencatat tiap probe akan menenggelamkan log unitnya.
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
			// Tiga langkah, ketiganya wajib dan tak satu pun menghasilkan galat
			// kalau dilupakan: tick yang menumpuk selama beku dikuras (kalau
			// tidak, probe menyala seketika sesudah tenggang), ticker disetel
			// ulang, dan probeLalu dimajukan (kalau tidak, probe berikutnya
			// melihat lompatan palsu kedua yang jaraknya sama).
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
			// Gap antar-probe ikut dicatat supaya kejadian berikutnya bisa
			// dipisahkan dalam satu pandangan: daemon yang benar-benar buntu
			// punya jarak sesuai jadwal, mesin yang beku tidak.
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
