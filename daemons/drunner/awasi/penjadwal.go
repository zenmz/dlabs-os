package awasi

import (
	"context"
	"fmt"
	"log"
	"sync"
	"time"

	"drunnerd/catat"
	"drunnerd/jadwal"
)

// DetakPenjadwal adalah granularitas penjadwal. Ia juga batas bawah
// schedule.every — jadwal yang lebih rapat dari satu detik ditolak parser
// alih-alih dijalankan sesukanya lalu dikira berlaku.
const DetakPenjadwal = time.Second

// Penjadwal menjalankan unit oneshot menurut jadwalnya.
//
// KENAPA TERPISAH DARI Pengawas. Unit service diawasi terus-menerus: ia punya
// backoff, health, dan penghitung crash-loop. Unit oneshot tidak punya satu pun
// dari itu — yang dipunyainya cuma "kapan berikutnya" dan "apa yang terjadi
// terakhir kali". Menjejalkan keduanya ke satu loop berarti kebijakan restart
// diam-diam berlaku pada run terjadwal, dan unit yang keluar dengan kode 1
// akan diulang backoff alih-alih menunggu jadwal berikutnya.
//
// Keputusan "apakah tick ini menyala" TIDAK ada di sini. Ia di jadwal.Lanjut,
// sebagai fungsi murni, karena kasus terpentingnya — mesin yang tidur semalam —
// tak bisa ditimbulkan skrip mana pun di mesin ini.
type Penjadwal struct {
	mu     sync.Mutex
	daftar map[string]*terjadwal

	// wg menghitung run yang sedang berlangsung, supaya penghentian runner bisa
	// MENUNGGU keduanya benar-benar mati. Tanpa itu, proses induk keluar sambil
	// meninggalkan run yang masih hidup — daemon yatim yang tak terawasi
	// siapa pun, dan tak ada yang mencatat bahwa ia ditinggalkan.
	wg sync.WaitGroup

	// akar adalah ctx seumur runner. Run diturunkan darinya, bukan dari ctx
	// pemanggil: `POST /units/x/run` yang klien-nya memutus koneksi tak boleh
	// membunuh run yang sudah dimulai.
	akar context.Context
}

type terjadwal struct {
	p       *Pengawas
	j       jadwal.Jadwal
	berikut time.Time

	jalan  int                        // run yang sedang berlangsung
	antre  bool                       // satu tick tertahan menunggu run selesai
	batal  map[int]context.CancelFunc // per nomor run
	nomor  int
	sedang sync.Mutex
}

func NewPenjadwal(akar context.Context) *Penjadwal {
	return &Penjadwal{daftar: map[string]*terjadwal{}, akar: akar}
}

// Daftarkan memasukkan unit ke jadwal. Nyala pertamanya dihitung dari SEKARANG,
// jadi runner yang menyala ulang tidak memicu gelombang run — dan runner
// direstart tiap kali binernya dibangun ulang, jadi ini bukan kasus langka.
func (s *Penjadwal) Daftarkan(p *Pengawas, j jadwal.Jadwal) {
	slug := p.Unit().Slug

	s.mu.Lock()
	defer s.mu.Unlock()

	// Unit yang sudah terdaftar dengan jadwal yang sama mempertahankan nyala
	// berikutnya. Menyetel ulang tiap pemindaian membuat unit berjadwal jarang
	// tak pernah menyala sama sekali: tiap lima detik jadwalnya didorong maju.
	if lama, ada := s.daftar[slug]; ada && lama.j.String() == j.String() {
		return
	}

	t := &terjadwal{p: p, j: j, berikut: j.Berikut(time.Now()), batal: map[int]context.CancelFunc{}}
	s.daftar[slug] = t
	p.setJadwal(t.berikut)
}

// Lepas mengeluarkan unit dari jadwal dan membatalkan run yang sedang jalan.
// Dipanggil saat unit dihentikan operator, lenyap dari manifest, atau berubah.
func (s *Penjadwal) Lepas(slug string) {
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

// TungguSelesai menunggu seluruh run yang sedang berlangsung berakhir. Ia
// TIDAK membatalkan apa pun sendiri — yang membatalkan adalah ctx akar yang
// sudah lebih dulu ditutup pemanggilnya.
func (s *Penjadwal) TungguSelesai() { s.wg.Wait() }

func (s *Penjadwal) Terdaftar(slug string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, ada := s.daftar[slug]
	return ada
}

// Jalan menyalakan loop penjadwal. Berhenti saat ctx dibatalkan; run yang
// sedang berlangsung ikut dibatalkan karena ctx-nya diturunkan dari sini.
func (s *Penjadwal) Jalan(ctx context.Context) {
	tick := time.NewTicker(DetakPenjadwal)
	defer tick.Stop()

	for {
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
			s.satuDetak(time.Now())
		}
	}
}

func (s *Penjadwal) satuDetak(sekarang time.Time) {
	s.mu.Lock()
	daftar := make([]*terjadwal, 0, len(s.daftar))
	for _, t := range s.daftar {
		daftar = append(daftar, t)
	}
	s.mu.Unlock()

	for _, t := range daftar {
		jalankan, berikut := jadwal.Lanjut(sekarang, t.berikut, t.j)
		if berikut != t.berikut {
			t.berikut = berikut
			t.p.setJadwal(berikut)
		}
		if jalankan {
			s.picu(t, "jadwal")
		}
	}
}

// Sekarang menjalankan unit di luar jadwalnya. Ia SENGAJA tidak menggeser nyala
// berikutnya: "jalankan sekarang" adalah pertanyaan tentang saat ini, bukan
// perintah untuk menjadwalkan ulang — dan jadwal yang bergeser tiap kali
// seseorang menekan tombol tak pernah lagi jatuh di waktu yang diminta manifest.
func (s *Penjadwal) Sekarang(slug string) error {
	s.mu.Lock()
	t, ada := s.daftar[slug]
	s.mu.Unlock()

	if !ada {
		return fmt.Errorf("%s tidak terjadwal", slug)
	}
	s.picu(t, "diminta operator")
	return nil
}

func (s *Penjadwal) picu(t *terjadwal, sebab string) {
	t.sedang.Lock()
	if t.jalan > 0 {
		switch t.j.Overlap {
		case jadwal.OverlapSkip:
			t.sedang.Unlock()
			t.p.catat(catat.Keluar, "drunner: run dilewati — yang sebelumnya masih jalan (overlap=skip)")
			return
		case jadwal.OverlapAntre:
			// Antrean berhenti di satu. Antrean tak berbatas adalah kebocoran
			// memori yang menyamar jadi fitur: unit yang tiap run-nya lebih
			// lama dari jadwalnya akan menumpuk selamanya, dan yang menumpuk
			// itu tak pernah bisa habis. Yang dibuang DILAPORKAN.
			if t.antre {
				t.sedang.Unlock()
				t.p.catat(catat.Keluar, "drunner: run dibuang — satu sudah mengantre (overlap=queue)")
				return
			}
			t.antre = true
			t.sedang.Unlock()
			t.p.catat(catat.Keluar, "drunner: run mengantre — yang sebelumnya masih jalan (overlap=queue)")
			return
		}
	}
	t.jalan++
	t.nomor++
	nomor := t.nomor

	ctxRun, batal := context.WithCancel(s.akar)
	t.batal[nomor] = batal
	t.sedang.Unlock()

	s.wg.Add(1)
	go s.jalankanSatu(ctxRun, t, nomor, sebab)
}

func (s *Penjadwal) jalankanSatu(ctx context.Context, t *terjadwal, nomor int, sebab string) {
	defer func() {
		t.sedang.Lock()
		if b, ada := t.batal[nomor]; ada {
			b()
			delete(t.batal, nomor)
		}
		t.jalan--
		ulang := t.antre && t.jalan == 0
		t.antre = false
		t.sedang.Unlock()

		// picu (yang menaikkan wg) dipanggil SEBELUM Done, supaya penghitungnya
		// tak pernah menyentuh nol di sela antara run yang selesai dan run
		// antrean yang menggantikannya.
		if ulang && s.akar.Err() == nil {
			s.picu(t, "antrean")
		}
		s.wg.Done()
	}()

	slug := t.p.Unit().Slug
	log.Printf("menjalankan %s (run #%d, %s)", slug, nomor, sebab)
	t.p.jalankanSekali(ctx, t.j.Tenggat, sebab)
}

// --- sisi Pengawas ---

func (p *Pengawas) setJadwal(berikut time.Time) {
	p.mu.Lock()
	p.berikut = berikut
	if p.status == Mati || p.status == Dimatikan {
		p.status = Terjadwal
	}
	p.mu.Unlock()
}

func (p *Pengawas) catat(al catat.Aliran, pesan string) {
	if p.log != nil {
		p.log.Catat(al, pesan)
	}
}

// jalankanSekali menjalankan unit tepat satu kali dan menunggunya selesai.
//
// Ia memakai ulang nyalakan/tunggu — jadi log, process group, dan catatan
// riwayat berperilaku persis sama dengan unit service — tapi TIDAK memakai
// loop restart, backoff, health, maupun penghitung crash-loop. Run yang gagal
// menunggu jadwal berikutnya; itulah bedanya oneshot dari service, dan
// menjalankannya lewat loop yang sama akan menghapus beda itu diam-diam.
func (p *Pengawas) jalankanSekali(induk context.Context, tenggat time.Duration, sebab string) {
	ctx, batal := context.WithTimeout(induk, tenggat)
	defer batal()

	mulai := time.Now()
	riwayatID, _ := p.store.MulaiRiwayat(p.u.Slug)

	pid, cmd, _, err := p.nyalakan()
	if err != nil {
		p.catat(catat.Galat, "drunner: gagal menjalankan: "+err.Error())
		if riwayatID != 0 {
			p.store.TutupRiwayat(riwayatID, -1, "", "gagal dijalankan: "+err.Error())
		}
		p.simpanHasil(mulai, -1, "", "gagal dijalankan: "+err.Error())
		return
	}

	p.mu.Lock()
	p.pid, p.mulaiPada, p.status, p.sebab = pid, mulai, Jalan, "run: "+sebab
	p.mu.Unlock()

	kode, sinyal := p.tunggu(ctx, pid, cmd)

	catatan := ""
	// Tenggat dinilai dari ctx INDUK yang masih hidup: kalau yang batal cuma
	// ctx run, sebabnya tenggat; kalau induknya juga batal, runner-nya yang
	// berhenti dan itu bukan kesalahan unitnya.
	if ctx.Err() != nil && induk.Err() == nil {
		catatan = fmt.Sprintf("tenggat %s terlampaui — dihentikan", tenggat)
		p.catat(catat.Galat, "drunner: "+catatan)
	}

	if riwayatID != 0 {
		p.store.TutupRiwayat(riwayatID, kode, sinyal, catatan)
	}
	p.store.LupakanProses(p.u.Slug)
	p.simpanHasil(mulai, kode, sinyal, catatan)
}

func (p *Pengawas) simpanHasil(mulai time.Time, kode int, sinyal, catatan string) {
	p.mu.Lock()
	defer p.mu.Unlock()

	p.pid = 0
	p.hasilRun = &HasilRun{
		SelesaiUnix: time.Now().Unix(),
		DurasiDtk:   int64(time.Since(mulai).Seconds()),
		Kode:        kode,
		Sinyal:      sinyal,
		Sebab:       catatan,
	}
	// Status kembali ke terjadwal, BUKAN mati. "mati" untuk unit oneshot
	// terbaca seperti kegagalan, padahal selesai adalah keadaan normalnya.
	if p.status == Jalan {
		p.status = Terjadwal
	}
	p.sebab = ""
	if catatan != "" {
		p.sebab = catatan
	}
}
