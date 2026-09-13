package logbook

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

	Out *LogFile
	Err *LogFile

	cincin *Ring
	siaran *Broadcast

	mu    sync.Mutex
	batal context.CancelFunc
}

// Open menyiapkan berkas log satu unit di dirLog.
func Open(dirLog, slug string, siaran *Broadcast) (*UnitLog, error) {
	out, err := OpenLogFile(filepath.Join(dirLog, slug+".log"))
	if err != nil {
		return nil, err
	}
	ern, err := OpenLogFile(filepath.Join(dirLog, slug+"-error.log"))
	if err != nil {
		out.CloseAll()
		return nil, err
	}
	return &UnitLog{
		Slug:   slug,
		Out:    out,
		Err:    ern,
		cincin: NewRing(muatCincin),
		siaran: siaran,
	}, nil
}

type logStream struct {
	berkas *LogFile
	ekor   *Tail
	nama   Stream
}

// Watch menyalakan pembaca ekor untuk kedua aliran, plus pemeriksa rotasi.
// Dipanggil sekali per unit, dan aman dipanggil ulang (yang lama dihentikan).
//
// SATU goroutine mengurus keduanya. Membaca di satu goroutine dan merotasi di
// goroutine lain membuat "tarik sisa, rotasi, ulang position" jadi tiga langkah
// yang bisa saling menyela — dan baris yang lewat di sela itu hilang tanpa
// jejak, pada saat yang justru paling perlu dibaca orang.
func (l *UnitLog) Watch(ukuranMaks int64, simpan int) {
	l.mu.Lock()
	if l.batal != nil {
		l.batal()
	}
	ctx, batal := context.WithCancel(context.Background())
	l.batal = batal
	l.mu.Unlock()

	// Begin dari UJUNG berkas, bukan dari awal: log yang sudah ada adalah
	// riwayat, dan menyiarkannya ulang tiap runner menyala akan terbaca
	// sebagai unit yang baru saja mengeluarkan semuanya lagi.
	aliran := []logStream{
		{l.Out, NewTail(l.Out.Path(), false), Keluar},
		{l.Err, NewTail(l.Err.Path(), false), Galat},
	}

	go l.rotate(ctx, aliran, ukuranMaks, simpan)
}

func (l *UnitLog) rotate(ctx context.Context, aliran []logStream, ukuranMaks int64, simpan int) {
	tick := time.NewTicker(jedaEkor)
	defer tick.Stop()
	periksa := time.NewTicker(jedaRotasi)
	defer periksa.Stop()

	tarik := func(a logStream) {
		for _, teks := range a.ekor.Read() {
			l.emit(a.nama, teks)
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
				if ukuranMaks <= 0 || a.berkas.Size() < ukuranMaks {
					continue
				}
				// Sisa ditarik lebih dulu (tepat di atas), baru berkasnya
				// dirotasi, baru posisinya diulang. Order ini yang membuat
				// baris terakhir sebelum rotasi tetap sampai ke panel.
				if _, err := a.berkas.Rotate(simpan); err != nil {
					// Kegagalan rotasi TIDAK didiamkan: berkas yang failed
					// dirotasi tumbuh sampai disk habis, dan dari luar itu
					// terlihat persis sama dengan "belum sampai ambang".
					l.Record(Galat, "drunner: rotasi "+a.berkas.Path()+" failed: "+err.Error())
					continue
				}
				a.ekor.Repeat()
			}
		}
	}
}

func (l *UnitLog) emit(al Stream, teks string) {
	b := Line{Slug: l.Slug, Stream: al, Teks: teks, Waktu: time.Now()}
	l.cincin.Add(b)
	l.siaran.Send(b)
}

// Record menyisipkan baris dari runner sendiri (bukan dari unit) ke aliran yang
// sama, supaya sebab sebuah restart terbaca berdampingan dengan keluaran unit
// yang menyebabkannya.
//
// Barisnya hanya DITULIS ke berkas; yang memancarkannya ke cincin & siaran
// tetap pembaca ekor, supaya tak ada baris yang muncul dua kali.
func (l *UnitLog) Record(al Stream, teks string) {
	berkas := l.Out
	if al == Galat {
		berkas = l.Err
	}
	if f := berkas.File(); f != nil {
		_, _ = f.WriteString(teks + "\n")
	}
}

func (l *UnitLog) Last(n int) []Line { return l.cincin.Get(n) }

func (l *UnitLog) CloseAll() {
	l.mu.Lock()
	if l.batal != nil {
		l.batal()
		l.batal = nil
	}
	l.mu.Unlock()
	_ = l.Out.CloseAll()
	_ = l.Err.CloseAll()
}
