package awasi

import (
	"context"
	"fmt"
	"os/exec"
	"sync"
	"syscall"
	"time"

	"drunnerd/catat"
	"drunnerd/keadaan"
	"drunnerd/sehat"
	"drunnerd/unit"
)

type Status string

const (
	Mati      Status = "mati"      // tak jalan, dan tak sedang diusahakan
	Bangun    Status = "bangun"    // proses ada, masih dalam tenggang health
	Jalan     Status = "jalan"     // proses ada dan (kalau ada health) sehat
	Berhenti  Status = "berhenti"  // sedang dihentikan
	CrashLoop Status = "crashloop" // berhenti dicoba: terlalu sering mati
	Diamati   Status = "diamati"   // ditemukan tapi belum diambil alih dari launchd
	Rusak     Status = "rusak"     // manifestnya tak sah
	Dimatikan Status = "dimatikan" // sengaja dimatikan operator atau enabled:false
	Terjadwal Status = "terjadwal" // oneshot: menunggu jadwalnya, bukan proses yang hidup
)

// Pengawas mengawasi satu unit.
type Pengawas struct {
	mu sync.Mutex

	u     unit.Unit
	store *keadaan.Store
	log   *catat.UnitLog

	status     Status
	pid        int
	mulaiPada  time.Time
	percobaan  int
	restart    int
	sebab      string
	sehatKata  string
	sehatGagal int

	adopsi *keadaan.Proses // diisi sekali sebelum jalan(), kalau ada yang bisa diadopsi

	// mulaiAdopsi = waktu proses yang diadopsi benar-benar menyala, dibaca dari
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

	// berikut dan hasilRun diisi Penjadwal, dibaca Ringkas. Pengawas tidak
	// menghitung jadwal sendiri — keputusan itu milik paket jadwal, dan
	// menyalinnya ke sini berarti dua tempat yang bisa berbeda pendapat.
	berikut  time.Time
	hasilRun *HasilRun

	// paksaRestart dinaikkan oleh health check: unit yang dibunuh karena buntu
	// harus dihidupkan lagi walau kebijakan restart-nya "never", sebab yang
	// membunuhnya adalah kita, bukan kegagalannya sendiri.
	paksaRestart bool
}

func NewPengawas(u unit.Unit, s *keadaan.Store, l *catat.UnitLog) *Pengawas {
	return &Pengawas{u: u, store: s, log: l, status: Mati}
}

func (p *Pengawas) Unit() unit.Unit {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.u
}

func (p *Pengawas) SetStatus(s Status) {
	p.mu.Lock()
	p.status = s
	p.mu.Unlock()
}

type Ringkas struct {
	Slug     string    `json:"slug"`
	Asal     unit.Asal `json:"asal"`
	Status   Status    `json:"status"`
	PID      int       `json:"pid,omitempty"`
	SejakDtk int64     `json:"uptime_detik,omitempty"`
	Restart  int       `json:"restart"`
	Sebab    string    `json:"sebab,omitempty"`
	Sehat    string    `json:"sehat,omitempty"`
	// Dikelola dilaporkan sebagai fakta tersendiri, bukan disimpulkan dari
	// status "diamati". Pembaca di luar Go (daemon:sync) memakainya untuk
	// memutuskan apakah boleh menulis plist launchd untuk slug ini — dan
	// menyimpulkannya dari label status berarti label itu tak boleh berubah
	// lagi selamanya tanpa membongkar penulis plist di sisi lain.
	Dikelola   bool              `json:"dikelola"`
	SehatGagal int               `json:"sehat_gagal,omitempty"`
	Rusak      string            `json:"rusak,omitempty"`
	Program    []string          `json:"program"`
	Cwd        string            `json:"cwd"`
	Env        map[string]string `json:"env"`
	Sidik      string            `json:"sidik"`
	Tipe       unit.Tipe         `json:"tipe"`
	Manifest   string            `json:"manifest"`

	// Jadwal kosong berarti unit ini bukan oneshot. BerikutUnix 0 berarti
	// terjadwal tapi belum dijadwalkan — unit yang dihentikan operator, atau
	// yang masih ditahan gerbang plist.
	Jadwal      string    `json:"jadwal,omitempty"`
	BerikutUnix int64     `json:"berikutnya_unix,omitempty"`
	RunTerakhir *HasilRun `json:"run_terakhir,omitempty"`
}

// HasilRun adalah hasil satu penjalanan unit oneshot.
type HasilRun struct {
	SelesaiUnix int64  `json:"selesai_unix"`
	DurasiDtk   int64  `json:"durasi_detik"`
	Kode        int    `json:"kode"`
	Sinyal      string `json:"sinyal,omitempty"`
	Sebab       string `json:"sebab,omitempty"`
}

func (p *Pengawas) Ringkas() Ringkas {
	p.mu.Lock()
	defer p.mu.Unlock()

	r := Ringkas{
		Slug: p.u.Slug, Asal: p.u.Asal, Status: p.status, PID: p.pid,
		Restart: p.restart, Sebab: p.sebab, Sehat: p.sehatKata, SehatGagal: p.sehatGagal,
		Rusak:   p.u.Rusak,
		Program: p.u.Program, Cwd: p.u.Cwd, Env: p.u.Env, Sidik: p.u.Sidik(),
		Tipe: p.u.Tipe, Manifest: p.u.PathManifest,
		RunTerakhir: p.hasilRun,
	}
	if p.u.Jadwal != nil {
		r.Jadwal = p.u.Jadwal.String()
		if !p.berikut.IsZero() {
			r.BerikutUnix = p.berikut.Unix()
		}
	}
	if p.store != nil {
		r.Dikelola, _ = BolehDijalankan(p.store, p.u.Slug)
	}
	if !p.mulaiPada.IsZero() && (p.status == Jalan || p.status == Bangun) {
		r.SejakDtk = int64(time.Since(p.mulaiPada).Seconds())
	}
	return r
}

// SiapAdopsi menandai bahwa proses yang tercatat masih milik unit ini, sehingga
// putaran pertama tidak men-spawn proses kedua.
func (p *Pengawas) SiapAdopsi(pr keadaan.Proses) {
	p.mu.Lock()
	p.adopsi = &pr
	p.mu.Unlock()
}

func (p *Pengawas) Mulai() {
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

	go p.jalan(ctx, selesai)
}

// Stop menghentikan unit dan MENUNGGU prosesnya benar-benar hilang. Menunggu
// itu bagian dari kontraknya: `restart` yang men-spawn sebelum yang lama mati
// akan gagal bind port, dan gejalanya terbaca seperti daemon yang rusak.
func (p *Pengawas) Stop() {
	p.mu.Lock()
	batal, selesai := p.batal, p.selesai
	p.mu.Unlock()

	if batal == nil || selesai == nil {
		return
	}
	batal()
	<-selesai
}

func (p *Pengawas) jalan(ctx context.Context, selesai chan struct{}) {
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

		pid, cmd, diadopsi, err := p.nyalakan()
		if err != nil {
			p.log.Catat(catat.Galat, "drunner: gagal menjalankan: "+err.Error())
			p.set(Mati, 0, "gagal dijalankan: "+err.Error())
			if !p.bolehCoba(ctx) {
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
			riwayatID, _ = p.store.MulaiRiwayat(p.u.Slug)
		}
		mulai := time.Now()

		p.mu.Lock()
		if diadopsi && !p.mulaiAdopsi.IsZero() {
			mulai = p.mulaiAdopsi
		}
		p.mulaiAdopsi = time.Time{}
		p.pid, p.mulaiPada, p.sebab = pid, mulai, ""
		p.status = Bangun
		if diadopsi {
			p.log.Catat(catat.Keluar, fmt.Sprintf("drunner: proses %d diadopsi (runner menyala ulang, unit tidak)", pid))
		}
		p.mu.Unlock()

		ctxProses, hentikanSehat := context.WithCancel(ctx)
		go p.jagaSehat(ctxProses, pid, mulai)

		kode, sinyal := p.tunggu(ctxProses, pid, cmd)
		hentikanSehat()

		umur := time.Since(mulai)
		if riwayatID != 0 {
			p.store.TutupRiwayat(riwayatID, kode, sinyal, p.sebabSaatIni())
		}
		p.store.LupakanProses(p.u.Slug)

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

		if !p.perluRestart(kode, sinyal) {
			p.set(Mati, 0, fmt.Sprintf("selesai dengan kode %d", kode))
			return
		}
		if !p.bolehCoba(ctx) {
			return
		}
	}
}

// nyalakan mengembalikan pid proses yang diawasi — hasil spawn baru, atau hasil
// adopsi proses yang sudah jalan.
func (p *Pengawas) nyalakan() (pid int, cmd *exec.Cmd, diadopsi bool, err error) {
	p.mu.Lock()
	ad := p.adopsi
	p.adopsi = nil
	u := p.u
	p.mu.Unlock()

	if ad != nil && MilikKita(ad.PID, ad.MulaiPada, ad.ArgvSidik) {
		p.mu.Lock()
		p.mulaiAdopsi = time.Time{}
		if t, ok := WaktuMulai(ad.MulaiPada); ok {
			p.mulaiAdopsi = t
		}
		p.mu.Unlock()
		return ad.PID, nil, true, nil
	}

	cmd, err = Jalankan(u.Program, u.Cwd, u.Env, p.log.Out.File(), p.log.Err.File())
	if err != nil {
		return 0, nil, false, err
	}
	pid = cmd.Process.Pid

	// Catatan adopsi ditulis SESUDAH proses ada, dan isinya dibaca dari ps —
	// bukan dari niat kita. Kalau ps tak bisa dibaca, catatannya tidak ditulis
	// sama sekali: catatan yang tak bisa diverifikasi lebih berbahaya daripada
	// tak ada catatan, karena ia akan membuat runner berikutnya mengadopsi
	// sesuatu yang belum tentu milik kita.
	if mulai, perintah, e := InfoProses(pid); e == nil {
		_ = p.store.CatatProses(keadaan.Proses{
			Slug: u.Slug, PID: pid, MulaiPada: mulai, ArgvSidik: SidikArgv(perintah),
		})
	}
	return pid, cmd, false, nil
}

// tunggu menanti proses berakhir. Proses hasil spawn ditunggu lewat Wait;
// proses yang DIADOPSI tak bisa — ia bukan anak kita lagi setelah runner
// restart, ia diwarisi launchd. Untuk yang itu satu-satunya cara adalah
// menanyai keberadaannya berulang, dan itu dinyatakan, bukan disamarkan.
func (p *Pengawas) tunggu(ctx context.Context, pid int, cmd *exec.Cmd) (kode int, sinyal string) {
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
			if !Hidup(pid) {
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
		dipaksa := Hentikan(pid, p.u.SinyalStop, p.u.TenggatStop)
		if dipaksa {
			p.log.Catat(catat.Galat, fmt.Sprintf(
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

func (p *Pengawas) perluRestart(kode int, sinyal string) bool {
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
		return kode != 0 || sinyal != ""
	}
}

// bolehCoba menegakkan batas crash-loop lalu menunggu backoff. Mengembalikan
// false kalau unit harus berhenti dicoba.
//
// launchd merestart selamanya tanpa memberi tahu siapa pun; unit yang rusak
// permanen di sana terlihat sama dengan unit yang sehat, karena keduanya
// "ada di daftar". Di sini ia berhenti, dan berhentinya punya nama.
func (p *Pengawas) bolehCoba(ctx context.Context) bool {
	p.mu.Lock()
	u := p.u
	p.percobaan++
	percobaan := p.percobaan
	p.mu.Unlock()

	n, err := p.store.RestartSejak(u.Slug, time.Now().Add(-u.CrashLoop.Jendela))
	if err == nil && n >= u.CrashLoop.Restart {
		pesan := fmt.Sprintf("%d kali dijalankan dalam %s — berhenti dicoba (crashloop). Perbaiki lalu: drunnerd start %s",
			n, u.CrashLoop.Jendela, u.Slug)
		p.log.Catat(catat.Galat, "drunner: "+pesan)
		p.set(CrashLoop, 0, pesan)
		return false
	}

	jeda := u.Backoff.Jeda(percobaan - 1)
	select {
	case <-time.After(jeda):
		return ctx.Err() == nil
	case <-ctx.Done():
		p.set(Mati, 0, "dihentikan")
		return false
	}
}

func (p *Pengawas) jagaSehat(ctx context.Context, pid int, mulai time.Time) {
	p.mu.Lock()
	s := p.u.Sehat
	slug := p.u.Slug
	p.mu.Unlock()

	if s == nil {
		// Tanpa health check, unit dianggap jalan begitu prosesnya ada. Itu
		// persis yang dijamin launchd hari ini — tak lebih.
		p.naikkanKeJalan("")
		return
	}

	select {
	case <-time.After(s.Tenggang):
	case <-ctx.Done():
		return
	}

	pen := &sehat.Penilai{Interval: s.Interval, Tenggat: s.Tenggat, Ambang: s.Ambang}
	// Dinormalisasi sama seperti di Penilai, supaya angka yang dilaporkan ke
	// log dan ke /units tak pernah berbunyi "1/0".
	ambang := s.Ambang
	if ambang < 1 {
		ambang = 1
	}

	// probeLalu memakai JAM DINDING: Round(0) melucuti pembacaan monotonik di
	// KEDUA ujung pengurangan. Tanpa itu, Sub memakai jalur monotonik dan
	// lompatan waktu — satu-satunya hal yang sedang dicari di sini — tak pernah
	// terlihat.
	var probeLalu time.Time

	t := time.NewTicker(s.Interval)
	defer t.Stop()
	for {
		awal := time.Now().Round(0)
		err := sehat.Periksa(ctx, s)
		akhir := time.Now().Round(0)
		if ctx.Err() != nil {
			return
		}

		j := sehat.Jeda{LamaProbe: akhir.Sub(awal)}
		if !probeLalu.IsZero() {
			j.AntarProbe = awal.Sub(probeLalu)
		}
		probeLalu = awal

		aksi, n, alasan := pen.Nilai(err != nil, j)

		switch aksi {
		case sehat.AksiSehat:
			p.mu.Lock()
			pulihDari := p.sehatGagal
			p.sehatGagal = 0
			p.mu.Unlock()
			// Pemulihan dicatat karena ia satu-satunya jejak yang tersisa
			// sesudah sehatKata kembali ke "ok" — tanpanya, tak ada cara
			// membuktikan kegagalan sub-ambang pernah benar-benar terjadi.
			if pulihDari > 0 {
				p.log.Catat(catat.Galat, fmt.Sprintf(
					"drunner: health %s pulih sesudah %d kegagalan berturut", slug, pulihDari))
			}
			p.naikkanKeJalan("ok")

		case sehat.AksiBelumCukup:
			p.mu.Lock()
			p.sehatKata = fmt.Sprintf("gagal %d/%d: %v", n, ambang, err)
			p.sehatGagal = n
			p.mu.Unlock()
			// Hanya kegagalan pertama tiap rentetan yang dicatat: unit
			// on_fail:report yang buntu permanen tak pernah berhenti gagal,
			// dan mencatat tiap probe akan menenggelamkan log unitnya.
			if n == 1 {
				p.log.Catat(catat.Galat, fmt.Sprintf(
					"drunner: health %s gagal (%v) — 1/%d, unit dibiarkan jalan",
					slug, err, ambang))
			}

		case sehat.AksiAbaikan:
			p.log.Catat(catat.Galat, fmt.Sprintf(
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

		case sehat.AksiTindak:
			if s.SaatGagal != unit.GagalRestart {
				p.mu.Lock()
				p.sehatKata = fmt.Sprintf("gagal %d/%d: %v", n, ambang, err)
				p.sehatGagal = n
				p.mu.Unlock()
				break
			}
			// Jarak antar-probe ikut dicatat supaya kejadian berikutnya bisa
			// dipisahkan dalam satu pandangan: daemon yang benar-benar buntu
			// punya jarak sesuai jadwal, mesin yang beku tidak.
			p.log.Catat(catat.Galat, fmt.Sprintf(
				"drunner: health %s gagal %dx berturut (%v) padahal proses %d masih hidup — "+
					"dihentikan untuk dijalankan ulang; jarak antar-probe %s",
				slug, n, err, pid, j.AntarProbe.Round(time.Millisecond)))
			p.mu.Lock()
			p.paksaRestart = true
			p.sebab = fmt.Sprintf("health gagal %dx berturut: %v", n, err)
			p.sehatGagal = n
			p.mu.Unlock()
			Hentikan(pid, p.u.SinyalStop, p.u.TenggatStop)
			return
		}

		select {
		case <-t.C:
		case <-ctx.Done():
			return
		}
	}
}

func (p *Pengawas) naikkanKeJalan(sehatKata string) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.status == Bangun || p.status == Jalan {
		p.status = Jalan
		if sehatKata != "" {
			p.sehatKata = sehatKata
		}
	}
}

func (p *Pengawas) set(s Status, pid int, sebab string) {
	p.mu.Lock()
	p.status, p.pid, p.sebab = s, pid, sebab
	p.mu.Unlock()
}

func (p *Pengawas) sebabSaatIni() string {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.sebab
}
