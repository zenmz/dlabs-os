package catat

import (
	"sync"
	"time"
)

type Baris struct {
	Slug   string    `json:"slug"`
	Aliran Aliran    `json:"aliran"`
	Teks   string    `json:"teks"`
	Waktu  time.Time `json:"waktu"`
}

// Cincin menyimpan baris terakhir sebuah unit di memori supaya `logs --tail`
// dan pembuka panel tak perlu membaca berkas dari awal.
type Cincin struct {
	mu    sync.Mutex
	isi   []Baris
	muat  int
	next  int
	penuh bool
}

func NewCincin(muat int) *Cincin {
	if muat <= 0 {
		muat = 200
	}
	return &Cincin{isi: make([]Baris, muat), muat: muat}
}

func (c *Cincin) Tambah(b Baris) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.isi[c.next] = b
	c.next = (c.next + 1) % c.muat
	if c.next == 0 {
		c.penuh = true
	}
}

func (c *Cincin) Ambil(n int) []Baris {
	c.mu.Lock()
	defer c.mu.Unlock()

	total := c.next
	if c.penuh {
		total = c.muat
	}
	if n <= 0 || n > total {
		n = total
	}
	out := make([]Baris, 0, n)
	for i := total - n; i < total; i++ {
		idx := i
		if c.penuh {
			idx = (c.next + i) % c.muat
		}
		out = append(out, c.isi[idx])
	}
	return out
}

// --- penyiaran ---

const bufferPenonton = 64

type penonton struct {
	mu    sync.Mutex
	ch    chan Baris
	tutup bool
}

// kirim menjatuhkan penonton yang tertinggal alih-alih memblokir penulis.
//
// Pemeriksaan "sudah tertutup?" berada DI DALAM mutex yang sama dengan yang
// menutup kanalnya. Kalau tidak, penonton yang baru saja ditutup goroutine-nya
// masih terdaftar saat siaran berikutnya lewat, dan `send on closed channel`
// memanikkan goroutine penyiar — panik di goroutine tak bisa ditangkap
// pemanggilnya, jadi satu panel lambat akan menjatuhkan SELURUH runner.
func (p *penonton) kirim(b Baris) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.tutup {
		return
	}
	select {
	case p.ch <- b:
	default:
		p.tutup = true
		close(p.ch)
	}
}

func (p *penonton) tutupPaksa() {
	p.mu.Lock()
	defer p.mu.Unlock()
	if !p.tutup {
		p.tutup = true
		close(p.ch)
	}
}

type Siaran struct {
	mu       sync.Mutex
	penonton map[*penonton]struct{}
}

func NewSiaran() *Siaran {
	return &Siaran{penonton: map[*penonton]struct{}{}}
}

func (s *Siaran) Langgan() (<-chan Baris, func()) {
	p := &penonton{ch: make(chan Baris, bufferPenonton)}
	s.mu.Lock()
	s.penonton[p] = struct{}{}
	s.mu.Unlock()

	return p.ch, func() {
		s.mu.Lock()
		delete(s.penonton, p)
		s.mu.Unlock()
		p.tutupPaksa()
	}
}

func (s *Siaran) Kirim(b Baris) {
	s.mu.Lock()
	daftar := make([]*penonton, 0, len(s.penonton))
	for p := range s.penonton {
		daftar = append(daftar, p)
	}
	s.mu.Unlock()

	for _, p := range daftar {
		p.kirim(b)
	}
}

func (s *Siaran) Jumlah() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return len(s.penonton)
}
