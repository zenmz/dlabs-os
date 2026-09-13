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

// SchedulerTick adalah granularitas penjadwal. Ia juga batas bawah
// schedule.every — jadwal yang lebih rapat dari satu detik ditolak parser
// alih-alih dijalankan sesukanya lalu dikira berlaku.
const SchedulerTick = time.Second

// Scheduler menjalankan unit oneshot menurut jadwalnya.
//
// KENAPA TERPISAH DARI Watcher. Unit service diawasi terus-menerus: ia punya
// backoff, health, dan penghitung crash-loop. Unit oneshot tidak punya satu pun
// dari itu — yang dipunyainya cuma "kapan berikutnya" dan "apa yang terjadi
// terakhir kali". Menjejalkan keduanya ke satu loop berarti kebijakan restart
// diam-diam berlaku pada run scheduled, dan unit yang keluar dengan kode 1
// akan diulang backoff alih-alih menunggu jadwal berikutnya.
//
// Keputusan "apakah tick ini menyala" TIDAK ada di sini. Ia di schedule.Due,
// sebagai fungsi murni, karena kasus terpentingnya — mesin yang tidur semalam —
// tak bisa ditimbulkan skrip mana pun di mesin ini.
type Scheduler struct {
	mu     sync.Mutex
	daftar map[string]*scheduled

	// wg menghitung run yang sedang berlangsung, supaya penghentian runner bisa
	// MENUNGGU keduanya benar-benar mati. Tanpa itu, proses induk keluar sambil
	// meninggalkan run yang masih hidup — daemon yatim yang tak terawasi
	// siapa pun, dan tak ada yang mencatat bahwa ia ditinggalkan.
	wg sync.WaitGroup

	// akar adalah ctx seumur runner. Run diturunkan darinya, bukan dari ctx
	// pemanggil: `POST /units/x/run` yang client-nya memutus koneksi tak boleh
	// membunuh run yang sudah dimulai.
	akar context.Context
}

type scheduled struct {
	p       *Watcher
	j       schedule.Schedule
	next time.Time

	running  int                        // run yang sedang berlangsung
	antre  bool                       // satu tick tertahan menunggu run selesai
	batal  map[int]context.CancelFunc // per nomor run
	nomor  int
	sedang sync.Mutex
}

func NewScheduler(akar context.Context) *Scheduler {
	return &Scheduler{daftar: map[string]*scheduled{}, akar: akar}
}

// Register memasukkan unit ke jadwal. Nyala pertamanya dihitung dari SEKARANG,
// jadi runner yang menyala ulang tidak memicu gelombang run — dan runner
// direstart tiap kali binernya dibangun ulang, jadi ini bukan kasus langka.
func (s *Scheduler) Register(p *Watcher, j schedule.Schedule) {
	slug := p.Unit().Slug

	s.mu.Lock()
	defer s.mu.Unlock()

	// Unit yang sudah terdaftar dengan jadwal yang sama mempertahankan nyala
	// berikutnya. Menyetel ulang tiap pemindaian membuat unit berjadwal jarang
	// tak pernah menyala sama sekali: tiap lima detik jadwalnya didorong maju.
	if lama, ada := s.daftar[slug]; ada && lama.j.String() == j.String() {
		return
	}

	t := &scheduled{p: p, j: j, next: j.Next(time.Now()), batal: map[int]context.CancelFunc{}}
	s.daftar[slug] = t
	p.setSchedule(t.next)
}

// Release mengeluarkan unit dari jadwal dan membatalkan run yang sedang running.
// Dipanggil saat unit dihentikan operator, lenyap dari manifest, atau berubah.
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

// WaitDone menunggu seluruh run yang sedang berlangsung berakhir. Ia
// TIDAK membatalkan apa pun sendiri — yang membatalkan adalah ctx akar yang
// sudah lebih dulu ditutup pemanggilnya.
func (s *Scheduler) WaitDone() { s.wg.Wait() }

func (s *Scheduler) Registered(slug string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, ada := s.daftar[slug]
	return ada
}

// Running menyalakan loop penjadwal. Berhenti saat ctx dibatalkan; run yang
// sedang berlangsung ikut dibatalkan karena ctx-nya diturunkan dari sini.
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

// Now menjalankan unit di luar jadwalnya. Ia SENGAJA tidak menggeser nyala
// berikutnya: "jalankan sekarang" adalah pertanyaan tentang saat ini, bukan
// perintah untuk menjadwalkan ulang — dan jadwal yang bergeser tiap kali
// seseorang menekan tombol tak pernah lagi jatuh di clock yang diminta manifest.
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
			// Antrean berhenti di satu. Antrean tak berbatas adalah kebocoran
			// memori yang menyamar jadi fitur: unit yang tiap run-nya lebih
			// lama dari jadwalnya akan menumpuk selamanya, dan yang menumpuk
			// itu tak pernah bisa habis. Yang dibuang DILAPORKAN.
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

		// trigger (yang menaikkan wg) dipanggil SEBELUM Done, supaya penghitungnya
		// tak pernah menyentuh nol di sela antara run yang selesai dan run
		// antrean yang menggantikannya.
		if ulang && s.akar.Err() == nil {
			s.trigger(t, "antrean")
		}
		s.wg.Done()
	}()

	slug := t.p.Unit().Slug
	log.Printf("menjalankan %s (run #%d, %s)", slug, nomor, sebab)
	t.p.runOnce(ctx, t.j.Tenggat, sebab)
}

// --- sisi Watcher ---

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

// runOnce menjalankan unit tepat satu kali dan menunggunya selesai.
//
// Ia memakai ulang launch/wait — jadi log, process group, dan catatan
// riwayat berperilaku persis sama dengan unit service — tapi TIDAK memakai
// loop restart, backoff, health, maupun penghitung crash-loop. Run yang failed
// menunggu jadwal berikutnya; itulah bedanya oneshot dari service, dan
// menjalankannya lewat loop yang sama akan menghapus beda itu diam-diam.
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
	// Tenggat dinilai dari ctx INDUK yang masih hidup: kalau yang batal cuma
	// ctx run, sebabnya tenggat; kalau induknya juga batal, runner-nya yang
	// berhenti dan itu bukan kesalahan unitnya.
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
	// Status kembali ke scheduled, BUKAN mati. "mati" untuk unit oneshot
	// terbaca seperti kegagalan, padahal selesai adalah keadaan normalnya.
	if p.status == Running {
		p.status = Terjadwal
	}
	p.sebab = ""
	if catatan != "" {
		p.sebab = catatan
	}
}
