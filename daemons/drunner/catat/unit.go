package catat

import (
	"context"
	"path/filepath"
	"sync"
	"time"
)

const (
	jedaEkor   = 300 * time.Millisecond
	jedaRotasi = 5 * time.Second
	muatCincin = 500
)

// UnitLog menggabungkan dua berkas (stdout & stderr) satu unit dengan cincin
// baris terakhir dan penyiarannya.
type UnitLog struct {
	Slug string

	Out *Berkas
	Err *Berkas

	cincin *Cincin
	siaran *Siaran

	mu    sync.Mutex
	batal context.CancelFunc
}

// Buka menyiapkan berkas log satu unit di dirLog.
func Buka(dirLog, slug string, siaran *Siaran) (*UnitLog, error) {
	out, err := BukaBerkas(filepath.Join(dirLog, slug+".log"))
	if err != nil {
		return nil, err
	}
	ern, err := BukaBerkas(filepath.Join(dirLog, slug+"-error.log"))
	if err != nil {
		out.Tutup()
		return nil, err
	}
	return &UnitLog{
		Slug:   slug,
		Out:    out,
		Err:    ern,
		cincin: NewCincin(muatCincin),
		siaran: siaran,
	}, nil
}

type aliranLog struct {
	berkas *Berkas
	ekor   *Ekor
	nama   Aliran
}

// Awasi menyalakan pembaca ekor untuk kedua aliran, plus pemeriksa rotasi.
// Dipanggil sekali per unit, dan aman dipanggil ulang (yang lama dihentikan).
//
// SATU goroutine mengurus keduanya. Membaca di satu goroutine dan merotasi di
// goroutine lain membuat "tarik sisa, rotasi, ulang posisi" jadi tiga langkah
// yang bisa saling menyela — dan baris yang lewat di sela itu hilang tanpa
// jejak, pada saat yang justru paling perlu dibaca orang.
func (l *UnitLog) Awasi(ukuranMaks int64, simpan int) {
	l.mu.Lock()
	if l.batal != nil {
		l.batal()
	}
	ctx, batal := context.WithCancel(context.Background())
	l.batal = batal
	l.mu.Unlock()

	// Mulai dari UJUNG berkas, bukan dari awal: log yang sudah ada adalah
	// riwayat, dan menyiarkannya ulang tiap runner menyala akan terbaca
	// sebagai unit yang baru saja mengeluarkan semuanya lagi.
	aliran := []aliranLog{
		{l.Out, NewEkor(l.Out.Path(), false), Keluar},
		{l.Err, NewEkor(l.Err.Path(), false), Galat},
	}

	go l.putar(ctx, aliran, ukuranMaks, simpan)
}

func (l *UnitLog) putar(ctx context.Context, aliran []aliranLog, ukuranMaks int64, simpan int) {
	tick := time.NewTicker(jedaEkor)
	defer tick.Stop()
	periksa := time.NewTicker(jedaRotasi)
	defer periksa.Stop()

	tarik := func(a aliranLog) {
		for _, teks := range a.ekor.Baca() {
			l.pancarkan(a.nama, teks)
		}
	}

	for {
		select {
		case <-ctx.Done():
			return

		case <-tick.C:
			for _, a := range aliran {
				tarik(a)
			}

		case <-periksa.C:
			for _, a := range aliran {
				tarik(a)
				if ukuranMaks <= 0 || a.berkas.Ukuran() < ukuranMaks {
					continue
				}
				// Sisa ditarik lebih dulu (tepat di atas), baru berkasnya
				// dirotasi, baru posisinya diulang. Urutan ini yang membuat
				// baris terakhir sebelum rotasi tetap sampai ke panel.
				if _, err := a.berkas.Rotasi(simpan); err != nil {
					// Kegagalan rotasi TIDAK didiamkan: berkas yang gagal
					// dirotasi tumbuh sampai disk habis, dan dari luar itu
					// terlihat persis sama dengan "belum sampai ambang".
					l.Catat(Galat, "drunner: rotasi "+a.berkas.Path()+" gagal: "+err.Error())
					continue
				}
				a.ekor.Ulang()
			}
		}
	}
}

func (l *UnitLog) pancarkan(al Aliran, teks string) {
	b := Baris{Slug: l.Slug, Aliran: al, Teks: teks, Waktu: time.Now()}
	l.cincin.Tambah(b)
	l.siaran.Kirim(b)
}

// Catat menyisipkan baris dari runner sendiri (bukan dari unit) ke aliran yang
// sama, supaya sebab sebuah restart terbaca berdampingan dengan keluaran unit
// yang menyebabkannya.
//
// Barisnya hanya DITULIS ke berkas; yang memancarkannya ke cincin & siaran
// tetap pembaca ekor, supaya tak ada baris yang muncul dua kali.
func (l *UnitLog) Catat(al Aliran, teks string) {
	berkas := l.Out
	if al == Galat {
		berkas = l.Err
	}
	if f := berkas.File(); f != nil {
		_, _ = f.WriteString(teks + "\n")
	}
}

func (l *UnitLog) Terakhir(n int) []Baris { return l.cincin.Ambil(n) }

func (l *UnitLog) Tutup() {
	l.mu.Lock()
	if l.batal != nil {
		l.batal()
		l.batal = nil
	}
	l.mu.Unlock()
	_ = l.Out.Tutup()
	_ = l.Err.Tutup()
}
