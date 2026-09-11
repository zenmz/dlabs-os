package awasi

import (
	"context"
	"fmt"
	"log"
	"path/filepath"
	"sort"
	"sync"
	"time"

	"drunnerd/bangun"
	"drunnerd/catat"
	"drunnerd/keadaan"
	"drunnerd/temu"
	"drunnerd/unit"
	"drunnerd/urut"
)

// Runner memegang seluruh unit dan menjaga keadaan nyata tetap sama dengan
// keadaan yang dideklarasikan manifest.
type Runner struct {
	mu sync.Mutex

	// muatMu menyerialkan MuatDari terhadap dirinya sendiri. Rekonsiliasi
	// berjalan di LUAR mu (ia menghentikan dan menjalankan proses, dan menahan
	// mu selama itu akan membekukan seluruh API), jadi dua pemuatan yang tumpang
	// tindih menyusun dua peta pengawas dari `lama` yang sama; yang terakhir
	// menang dan pengawas milik penantangnya bocor — proses hidup yang tak lagi
	// diawasi siapa pun, dan tak ada galat yang menyebutkannya.
	muatMu sync.Mutex

	akar   string
	dirLog string
	store  *keadaan.Store
	siaran *catat.Siaran

	pengawas map[string]*Pengawas
	log      map[string]*catat.UnitLog
	temuan   temu.Hasil
	hilang   map[string][]string

	// capTerpasang adalah cap discovery yang terakhir benar-benar dipasang, dari
	// jalur mana pun — pemindai maupun POST /reload. Pemindai yang memakai
	// catatannya sendiri akan memuat ulang sekali lagi beberapa detik sesudah
	// tiap `daemon:sync`, karena perubahan yang sudah terpasang lewat HTTP masih
	// tampak baru baginya.
	capTerpasang string

	// hidup menandai bahwa MulaiSemua sudah lewat. Sebelum itu MuatDari tak
	// menjalankan apa pun: jalur boot sengaja memuat dulu, mengadopsi proses
	// yang selamat, baru menjalankan sisanya dalam urutan requires. Memulai unit
	// dari dalam pemuatan pertama akan mendahului adopsi — dan menyalakan
	// salinan kedua dari proses yang sebenarnya masih hidup.
	hidup bool

	// penjadwal memegang unit oneshot. Ia terpisah dari peta pengawas karena
	// pertanyaannya berbeda: pengawas menjawab "apakah proses ini masih hidup",
	// penjadwal menjawab "kapan berikutnya".
	penjadwal *Penjadwal
}

func NewRunner(ctx context.Context, akar, dirLog string, s *keadaan.Store, siaran *catat.Siaran) *Runner {
	return &Runner{
		akar: akar, dirLog: dirLog, store: s, siaran: siaran,
		pengawas:  map[string]*Pengawas{},
		log:       map[string]*catat.UnitLog{},
		penjadwal: NewPenjadwal(ctx),
	}
}

func (r *Runner) Penjadwal() *Penjadwal { return r.penjadwal }

func (r *Runner) Siaran() *catat.Siaran { return r.siaran }

// Muat menemukan ulang unit dari disk lalu menyelaraskan pengawas.
func (r *Runner) Muat(ctx context.Context) error {
	temuan, err := temu.Temukan(r.akar)
	if err != nil {
		return err
	}
	r.MuatDari(ctx, temuan)
	return nil
}

// MuatDari menyelaraskan pengawas dengan hasil discovery yang SUDAH dibaca —
// TANPA menyentuh proses yang unitnya tak berubah.
//
// Discovery diterima sebagai argumen, bukan dibaca di sini, karena pemindai
// periodik sudah memegangnya untuk menghitung cap. Membacanya ulang bukan cuma
// kerja ganda: di antara pembacaan pemindai dan pembacaan ini ada jendela ketika
// manifest bisa berubah lagi, dan yang terpasang lalu bukan yang dinilai layak.
//
// Pembandingnya sidik ternormalisasi (argv+cwd+env), bukan waktu ubah berkas:
// menyunting deskripsi manifest atau merapikan spasi tak boleh merestart tujuh
// daemon sekaligus.
func (r *Runner) MuatDari(ctx context.Context, temuan temu.Hasil) {
	r.muatMu.Lock()
	defer r.muatMu.Unlock()

	pesanan, hilang, errUrut := urut.Urutan(temuan.Sah())
	if errUrut != nil {
		// Lingkaran requires TIDAK menghentikan runner: unit yang tak terlibat
		// tetap harus dilayani. Ia dilaporkan, dan yang terlibat tak dijalankan.
		log.Printf("PERINGATAN: %v", errUrut)
	}

	r.mu.Lock()
	r.temuan = temuan
	r.hilang = hilang
	lama := r.pengawas
	hidup := r.hidup
	r.mu.Unlock()

	baru := map[string]*Pengawas{}
	perluMulai := map[string]bool{}

	for _, u := range temuan.Unit {
		p, ada := lama[u.Slug]
		if !ada {
			l, err := r.logUnit(u)
			if err != nil {
				log.Printf("PERINGATAN: log %s: %v", u.Slug, err)
				continue
			}
			l.Awasi(u.Log.UkuranMaks, u.Log.Simpan)
			p = NewPengawas(u, r.store, l)
			baru[u.Slug] = p
			// Unit yang baru muncul HARUS dijalankan di sini. Cuma
			// mendaftarkannya berarti paket yang baru dipasang menempati satu
			// baris di /units dan tak pernah menyala sampai ada yang merestart
			// runner — tanpa satu galat pun, dan tanpa apa pun yang mengaitkan
			// daemon yang diam itu dengan pemasangan tadi.
			perluMulai[u.Slug] = true
			continue
		}

		baru[u.Slug] = p
		if p.Unit().Sidik() == u.Sidik() && p.Unit().Rusak == u.Rusak {
			// Kebijakan yang tak masuk sidik (restart, health, rotasi log)
			// tetap diperbarui — ia berlaku pada putaran berikutnya tanpa
			// perlu memutus proses yang sedang sehat.
			p.mu.Lock()
			p.u = u
			p.mu.Unlock()
			continue
		}

		p.Stop()
		// Jadwal lama dilepas SEBELUM unitnya ditukar: run yang sedang jalan
		// memakai argv lama, dan membiarkannya berarti manifest yang sudah
		// diganti masih menjalankan program yang sudah tak dideklarasikan.
		r.penjadwal.Lepas(u.Slug)
		p.mu.Lock()
		p.u = u
		p.mu.Unlock()
		// Yang memutuskan boleh-tidaknya unit ini menyala adalah mulaiSatu, dan
		// hanya mulaiSatu. Menebaknya dari status yang teramati sebelum Stop
		// adalah pembacaan KEDUA atas pertanyaan yang sama, dan pembacaan itu
		// salah persis di kasus yang paling penting: unit yang manifestnya
		// sempat rusak berstatus `rusak`, bukan `jalan`, sehingga manifest yang
		// diperbaiki tak pernah menghidupkannya kembali.
		perluMulai[u.Slug] = true
	}

	// Unit yang lenyap dari manifest dihentikan — tapi TIDAK dihapus artefaknya.
	// Membongkar berkas atas dasar "manifestnya tak terbaca hari ini" adalah
	// persis kegagalan yang membuat satu koma salah ketik di PHP menyapu daemon
	// yang sehat.
	for slug, p := range lama {
		if _, masih := baru[slug]; masih {
			continue
		}
		log.Printf("unit %s hilang dari manifest — dihentikan (artefak tak disentuh)", slug)
		r.penjadwal.Lepas(slug)
		p.Stop()
		r.tutupLog(slug)
	}

	r.mu.Lock()
	r.pengawas = baru
	r.capTerpasang = temu.Cap(temuan)
	r.mu.Unlock()

	if !hidup {
		// Boot: MulaiSemua yang menjalankan, sesudah adopsi.
		return
	}

	// Urutan requires berlaku juga di sini. Dua paket yang dipasang sekaligus
	// dan saling bergantung akan menyala terbalik kalau yang dipakai adalah
	// urutan iterasi peta.
	for _, slug := range pesanan {
		if perluMulai[slug] {
			delete(perluMulai, slug)
			if p, ada := baru[slug]; ada {
				r.mulaiSatu(ctx, p)
			}
		}
	}
	// Sisanya: unit rusak dan unit yang tak masuk pesanan karena terlibat
	// lingkaran requires. Tetap dilayani supaya statusnya terisi dengan sebab
	// yang bisa dibaca, bukan dibiarkan kosong.
	for _, slug := range urutSlug(perluMulai) {
		if p, ada := baru[slug]; ada {
			r.mulaiSatu(ctx, p)
		}
	}
}

// Pindai membaca ulang manifest secara berkala dan memasang perubahannya
// sendiri, tanpa menunggu siapa pun memanggil reload.
//
// Kenapa polling dan bukan fsnotify: yang harus terdeteksi bukan hanya berkas
// yang berubah, tapi DIREKTORI PAKET YANG BARU MUNCUL — `plugin:install`
// membuat plugins/Anu/ beserta manifestnya sekaligus, dan penonton yang
// hanya memegang daftar berkas yang sudah ada tak akan pernah melihatnya. Itu
// menuntut menonton tiap direktori induk juga, satu fd per direktori di kqueue
// macOS, demi menghemat lima glob dan belasan berkas JSON kecil per beberapa
// detik. Harganya tak sepadan, dan dependensinya nyata.
//
// jeda <= 0 mematikan pemindai sepenuhnya.
func (r *Runner) Pindai(ctx context.Context, jeda time.Duration) {
	if jeda <= 0 {
		log.Printf("pemindai manifest dimatikan — perubahan hanya berlaku lewat reload")
		return
	}

	// Keadaan saat ini sudah dipasang oleh jalur boot. Tanpa ini, pembacaan
	// pertama pemindai terlihat sebagai perubahan dan seluruh unit dipasang
	// ulang beberapa detik sesudah runner menyala.
	var penentu temu.Penentu
	penentu.Pasang(r.capSekarang())

	t := time.NewTicker(jeda)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			temuan, err := temu.Temukan(r.akar)
			if err != nil {
				log.Printf("PERINGATAN: pemindai manifest: %v", err)
				continue
			}
			cap := temu.Cap(temuan)
			if cap == r.capSekarang() {
				// Sudah terpasang — lewat reload HTTP, misalnya. Disamakan
				// tanpa penantian: menunggunya "mantap" lebih dulu hanya
				// menunda pengakuan atas keadaan yang memang sudah berlaku.
				penentu.Pasang(cap)
				continue
			}
			if !penentu.Nilai(cap) {
				// Dicatat, bukan didiamkan. Penahanan ini punya bentuk yang
				// sama dengan "pemindai tidak bekerja" kalau dilihat dari luar,
				// dan tanpa baris ini tak ada cara membedakan keduanya —
				// termasuk oleh skrip yang mencoba membuktikannya.
				log.Printf("perubahan manifest ditahan — menunggu pembacaan kedua")
				continue
			}
			log.Printf("manifest berubah — memuat ulang")
			r.MuatDari(ctx, temuan)
		}
	}
}

func (r *Runner) capSekarang() string {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.capTerpasang
}

func (r *Runner) logUnit(u unit.Unit) (*catat.UnitLog, error) {
	r.mu.Lock()
	l, ada := r.log[u.Slug]
	r.mu.Unlock()
	if ada {
		return l, nil
	}
	l, err := catat.Buka(r.dirLog, u.Slug, r.siaran)
	if err != nil {
		return nil, err
	}
	r.mu.Lock()
	// Pemuatan sudah diserialkan muatMu, tapi peta yang sama dibaca API di
	// goroutine lain: menulisnya tanpa mu adalah data race yang tak pernah
	// terlihat sampai pemindai memanggilnya ratusan kali sehari.
	if lama, ada := r.log[u.Slug]; ada {
		r.mu.Unlock()
		l.Tutup()
		return lama, nil
	}
	r.log[u.Slug] = l
	r.mu.Unlock()
	return l, nil
}

func (r *Runner) tutupLog(slug string) {
	r.mu.Lock()
	l, ada := r.log[slug]
	if ada {
		delete(r.log, slug)
	}
	r.mu.Unlock()
	if ada {
		l.Tutup()
	}
}

// urutSlug mengembalikan kunci peta dalam urutan yang stabil. Urutan iterasi
// peta Go acak, dan unit yang dijalankan menurut urutan acak adalah unit yang
// kadang menyala sebelum yang dibutuhkannya.
func urutSlug(m map[string]bool) []string {
	out := make([]string, 0, len(m))
	for k := range m {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}

// AdopsiYangTersisa mencocokkan catatan proses dengan proses yang benar-benar
// hidup, dan menandai yang cocok supaya tidak di-spawn ulang.
//
// Ini yang membuat `kill -9 drunnerd` bukan bencana: launchd membangkitkan
// runner, dan tujuh daemon di bawahnya tidak ikut mati maupun terduplikasi.
func (r *Runner) AdopsiYangTersisa() (diadopsi []string, dilupakan []string) {
	catatan, err := r.store.SemuaProses()
	if err != nil {
		log.Printf("PERINGATAN: baca catatan proses: %v", err)
		return nil, nil
	}

	r.mu.Lock()
	pengawas := r.pengawas
	r.mu.Unlock()

	for _, c := range catatan {
		p, ada := pengawas[c.Slug]
		// Run terjadwal TIDAK diadopsi. Adopsi hanya masuk akal untuk proses
		// yang memang harus terus hidup; run oneshot yang selamat dari matinya
		// runner akan diambil oleh nyalakan() milik run BERIKUTNYA — dan run
		// berikutnya lalu "berjalan" tanpa pernah menjalankan apa pun,
		// menerapkan tenggatnya sendiri pada proses lain, dan selesai dengan
		// exit code milik sesuatu yang tak pernah ia mulai. Catatannya dibuang;
		// prosesnya, seperti selalu, tidak disentuh.
		if ada && p.Unit().Tipe == unit.TipeOneshot {
			_ = r.store.LupakanProses(c.Slug)
			dilupakan = append(dilupakan, c.Slug+" (run terjadwal, tak diadopsi)")
			continue
		}
		if !ada || !MilikKita(c.PID, c.MulaiPada, c.ArgvSidik) {
			// PID yang tak lolos verifikasi TIDAK DIBUNUH. Nomor PID didaur
			// ulang sistem; yang menempatinya sekarang bisa milik siapa saja.
			_ = r.store.LupakanProses(c.Slug)
			dilupakan = append(dilupakan, c.Slug)
			continue
		}
		p.SiapAdopsi(c)
		diadopsi = append(diadopsi, c.Slug)
	}
	sort.Strings(diadopsi)
	sort.Strings(dilupakan)
	return diadopsi, dilupakan
}

// MulaiSemua menjalankan unit yang sudah diambil alih, dalam urutan requires.
func (r *Runner) MulaiSemua(ctx context.Context) {
	r.mu.Lock()
	temuan := r.temuan
	pengawas := r.pengawas
	r.mu.Unlock()

	pesanan, _, err := urut.Urutan(temuan.Sah())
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
		r.mulaiSatu(ctx, p)
	}

	// Unit rusak & unit yang belum diambil alih tetap diberi status supaya
	// muncul di daftar dengan sebab yang bisa dibaca.
	for _, p := range pengawas {
		if p.Ringkas().Status == Mati {
			r.tandaiTakJalan(p)
		}
	}

	// Sejak titik ini pemuatan berikutnya boleh menjalankan sendiri unit yang
	// baru muncul. Sebelumnya tidak: adopsi berjalan di antara pemuatan pertama
	// dan pemanggilan ini, dan unit yang dijalankan lebih awal adalah salinan
	// kedua dari proses yang masih hidup.
	r.mu.Lock()
	r.hidup = true
	r.mu.Unlock()
}

func (r *Runner) mulaiSatu(ctx context.Context, p *Pengawas) {
	u := p.Unit()

	if !u.Sah() {
		p.SetStatus(Rusak)
		return
	}
	if boleh, sebab := r.bolehDijalankan(u.Slug); !boleh {
		p.set(Diamati, 0, sebab)
		return
	}
	if !u.Aktif {
		p.SetStatus(Dimatikan)
		return
	}
	if mati, _ := r.store.Dimatikan(u.Slug); mati {
		p.SetStatus(Dimatikan)
		return
	}
	if u.Tipe == unit.TipeOneshot {
		// Build tetap dijalankan: unit oneshot boleh punya artefak seperti unit
		// service, dan menundanya sampai nyala pertama berarti kegagalan build
		// muncul berjam-jam sesudah manifestnya dipasang.
		if hasil, err := bangun.Bangun(ctx, r.akar, u, false); err != nil {
			p.set(Mati, 0, "build gagal: "+err.Error())
			if l, ada := r.LogUnit(u.Slug); ada {
				l.Catat(catat.Galat, "drunner: "+err.Error())
			}
			return
		} else if hasil.Dijalankan {
			log.Printf("%s: build dijalankan", u.Slug)
		}
		r.penjadwal.Daftarkan(p, *u.Jadwal)
		log.Printf("menjadwalkan %s (%s)", u.Slug, u.Jadwal)
		return
	}

	if hasil, err := bangun.Bangun(ctx, r.akar, u, false); err != nil {
		p.set(Mati, 0, "build gagal: "+err.Error())
		if l, ada := r.log[u.Slug]; ada {
			l.Catat(catat.Galat, "drunner: "+err.Error())
		}
		return
	} else if hasil.Dijalankan {
		log.Printf("%s: build dijalankan", u.Slug)
	}

	// Dicatat sebelum spawn, dan untuk SETIAP unit. Sebelumnya jejak satu-satunya
	// di stdout runner adalah baris "build dijalankan", yang tak muncul untuk unit
	// tanpa langkah build — jadi unit yang paling sering dipertanyakan orang
	// (dropin units.d) justru yang paling sedikit meninggalkan jejak.
	log.Printf("menjalankan %s", u.Slug)
	p.Mulai()
}

// bolehDijalankan menerapkan kaidah bawaan runner: unit yang ditemukan
// DIJALANKAN, kecuali ada pihak lain yang masih berwenang menjalankannya.
//
// Bawaannya sengaja "jalan", bukan "tunggu perintah". Paket sudah membawa
// setup-nya sendiri di manifest; menuntut satu langkah manual sesudah tiap
// install berarti daemon yang tak menyala dan tak ada yang tahu kenapa.
//
// Dua hal yang bisa menahannya, dan keduanya harus bisa dibedakan dari
// "belum diputuskan":
//
//  1. plist launchd untuk slug itu masih ada — launchd akan menjalankannya
//     sendiri saat login berikutnya, dan dua proses berebut satu port tak
//     menghasilkan galat, cuma daemon yang berperilaku aneh.
//  2. operator sudah melepasnya lewat `kembalikan` (tercatat dikelola = 0).
func (r *Runner) bolehDijalankan(slug string) (bool, string) {
	return BolehDijalankan(r.store, slug)
}

// BolehDijalankan dipakai DUA pihak dan harus menjawab sama untuk keduanya:
// runner (apakah unit ini dinyalakan) dan laporan /units (apakah runner
// berwenang atas unit ini). Kalau keduanya memakai jawaban yang berbeda,
// `daemon:sync` akan mengira unit yang dijalankan runner masih bebas lalu
// menulis plist untuknya — dan pada reload berikutnya runner melihat plist itu
// lalu berhenti menjalankannya. Daemonnya mati, dan tak ada satu galat pun.
func BolehDijalankan(st *keadaan.Store, slug string) (bool, string) {
	kelola, tercatat, _ := st.KelolaTercatat(slug)
	if tercatat && !kelola {
		return false, "dilepas dari runner (`drunnerd ambil-alih " + slug + "` untuk mengambilnya lagi)"
	}
	if !tercatat && PlistAda(slug) {
		return false, "masih dipegang launchd (`drunnerd ambil-alih " + slug + "` untuk memindahkannya)"
	}
	return true, ""
}

func (r *Runner) tandaiTakJalan(p *Pengawas) {
	u := p.Unit()
	switch {
	case !u.Sah():
		p.SetStatus(Rusak)
	default:
		if boleh, sebab := r.bolehDijalankan(u.Slug); !boleh {
			p.set(Diamati, 0, sebab)
		}
	}
}

// HentikanSemua menghentikan dalam urutan TERBALIK dari urutan start.
func (r *Runner) HentikanSemua() {
	r.mu.Lock()
	temuan := r.temuan
	pengawas := r.pengawas
	r.mu.Unlock()

	pesanan, _, err := urut.Urutan(temuan.Sah())
	if err != nil {
		for slug := range pengawas {
			pesanan = append(pesanan, slug)
		}
		sort.Strings(pesanan)
	}

	var wg sync.WaitGroup
	for _, slug := range urut.Balik(pesanan) {
		p, ada := pengawas[slug]
		if !ada {
			continue
		}
		wg.Add(1)
		go func(p *Pengawas) { defer wg.Done(); p.Stop() }(p)
	}
	wg.Wait()

	// Run terjadwal tak punya goroutine pengawas, jadi p.Stop() di atas tak
	// menyentuhnya. Menunggunya di sini adalah syarat dari janji "runner
	// berhenti rapi = seluruh unitnya ikut berhenti": tanpa ini, proses induk
	// keluar sementara run yang sedang jalan tetap hidup tanpa pengawas.
	r.penjadwal.TungguSelesai()
}

// --- operasi per unit ---

func (r *Runner) Pengawas(slug string) (*Pengawas, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	p, ada := r.pengawas[slug]
	return p, ada
}

func (r *Runner) Semua() []Ringkas {
	r.mu.Lock()
	daftar := make([]*Pengawas, 0, len(r.pengawas))
	for _, p := range r.pengawas {
		daftar = append(daftar, p)
	}
	r.mu.Unlock()

	out := make([]Ringkas, 0, len(daftar))
	for _, p := range daftar {
		out = append(out, p.Ringkas())
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Slug < out[j].Slug })
	return out
}

func (r *Runner) Temuan() temu.Hasil {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.temuan
}

func (r *Runner) Hilang() map[string][]string {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.hilang
}

func (r *Runner) LogUnit(slug string) (*catat.UnitLog, bool) {
	r.mu.Lock()
	defer r.mu.Unlock()
	l, ada := r.log[slug]
	return l, ada
}

func (r *Runner) Start(ctx context.Context, slug string) error {
	p, ada := r.Pengawas(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if err := r.store.SetDimatikan(slug, false); err != nil {
		return err
	}
	r.mulaiSatu(ctx, p)
	return nil
}

func (r *Runner) Stop(slug string) error {
	p, ada := r.Pengawas(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if err := r.store.SetDimatikan(slug, true); err != nil {
		return err
	}
	// Unit oneshot tak punya goroutine pengawas, jadi p.Stop() saja tak
	// menghentikan apa pun padanya: yang harus dicabut adalah jadwalnya, dan
	// run yang sedang berlangsung. Tanpa ini `stop` menjawab ok lalu unitnya
	// tetap menyala tiap tick — dan tak ada satu galat pun yang menyertainya.
	r.penjadwal.Lepas(slug)
	p.Stop()
	p.SetStatus(Dimatikan)
	return nil
}

// Jalankan memicu satu run unit oneshot di luar jadwalnya. Ia menolak unit yang
// tidak terjadwal alih-alih diam: unit service yang diminta "run" hampir pasti
// salah ketik untuk "restart", dan menjalankan restart diam-diam atas nama
// perintah lain adalah kejutan yang mahal.
func (r *Runner) Jalankan(slug string) error {
	if _, ada := r.Pengawas(slug); !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	if mati, _ := r.store.Dimatikan(slug); mati {
		return fmt.Errorf("unit %q sedang dimatikan — `drunnerd start %s` dulu", slug, slug)
	}
	return r.penjadwal.Sekarang(slug)
}

// RunRingkas adalah bentuk kawat satu baris riwayat. Waktunya detik-unix, sama
// seperti sisa API — bukan RFC3339 — supaya pembaca di sisi lain tak perlu
// mengurai dua format tanggal yang berbeda dari satu daemon yang sama.
type RunRingkas struct {
	MulaiUnix   int64  `json:"mulai_unix"`
	SelesaiUnix int64  `json:"selesai_unix,omitempty"`
	DurasiDtk   int64  `json:"durasi_detik,omitempty"`
	Kode        *int   `json:"kode,omitempty"`
	Sinyal      string `json:"sinyal,omitempty"`
	Sebab       string `json:"sebab,omitempty"`
}

func (r *Runner) Riwayat(slug string, batas int) ([]RunRingkas, error) {
	daftar, err := r.store.RiwayatTerakhir(slug, batas)
	if err != nil {
		return nil, err
	}
	out := make([]RunRingkas, 0, len(daftar))
	for _, x := range daftar {
		b := RunRingkas{MulaiUnix: x.MulaiPada.Unix(), Kode: x.ExitCode, Sinyal: x.Sinyal, Sebab: x.Sebab}
		if x.Selesai != nil {
			b.SelesaiUnix = x.Selesai.Unix()
			b.DurasiDtk = int64(x.Selesai.Sub(x.MulaiPada).Seconds())
		}
		out = append(out, b)
	}
	return out, nil
}

func (r *Runner) Restart(ctx context.Context, slug string) error {
	p, ada := r.Pengawas(slug)
	if !ada {
		return fmt.Errorf("unit %q tak dikenal", slug)
	}
	p.Stop()
	if err := r.store.SetDimatikan(slug, false); err != nil {
		return err
	}
	r.mulaiSatu(ctx, p)
	return nil
}

func (r *Runner) DirLog() string { return r.dirLog }

func DirLogBawaan(akar string) string { return filepath.Join(akar, "storage", "logs", "drunner") }
