package main

import (
	"context"
	"math"
	"sync"
	"time"

	"github.com/shirou/gopsutil/v3/cpu"
	"github.com/shirou/gopsutil/v3/disk"
	"github.com/shirou/gopsutil/v3/mem"
)

// Sample adalah satu snapshot metrik host pada satu titik waktu.
type Sample struct {
	TS     int64     `json:"ts"` // unix seconds
	CPU    float64   `json:"cpu_pct"`
	PerCPU []float64 `json:"per_cpu_pct,omitempty"` // util % tiap core, index = nomor core
	RAM    Usage     `json:"ram"`
	Swap   Usage     `json:"swap"`
	Disk   Usage     `json:"disk"`
}

// Usage dipakai untuk RAM maupun disk (bytes + persen).
type Usage struct {
	Used  uint64  `json:"used"`
	Total uint64  `json:"total"`
	Pct   float64 `json:"pct"`
}

// Collector menyimpan ring buffer in-memory + pub/sub untuk SSE.
type Collector struct {
	mountpoint string
	histSize   int

	mu      sync.RWMutex
	ring    []Sample
	latest  Sample
	hasData bool

	subMu sync.Mutex
	subs  map[chan Sample]struct{}
	wake  chan struct{} // cap 1: sinyal edge 0->1 dari Subscribe ke Run (naik ke cadence cepat)
}

func NewCollector(mountpoint string, histSize int) *Collector {
	if histSize < 1 {
		histSize = 1
	}
	return &Collector{
		mountpoint: mountpoint,
		histSize:   histSize,
		ring:       make([]Sample, 0, histSize),
		subs:       make(map[chan Sample]struct{}),
		wake:       make(chan struct{}, 1),
	}
}

// primeCPU mereset baseline delta cpu.Percent. percpu=false dan percpu=true punya
// state delta terpisah di gopsutil, jadi dua-duanya perlu di-prime supaya pembacaan
// berikutnya berupa delta atas jendela yang benar (bukan delta atas gap idle).
func (c *Collector) primeCPU() {
	_, _ = cpu.Percent(0, false)
	_, _ = cpu.Percent(0, true)
}

// subCount mengembalikan jumlah subscriber SSE aktif (dipakai Run untuk memilih cadence).
func (c *Collector) subCount() int {
	c.subMu.Lock()
	n := len(c.subs)
	c.subMu.Unlock()
	return n
}

// sample membaca CPU/RAM/disk sekali. CPU memakai cpu.Percent(0,...) yang
// menghitung delta sejak pemanggilan sebelumnya (non-blocking) — jadi jendela
// sampling = jarak antar tick, bukan blocking 1 detik per panggilan.
func (c *Collector) sample() Sample {
	s := Sample{TS: time.Now().Unix()}

	if pcts, err := cpu.Percent(0, false); err == nil && len(pcts) > 0 {
		s.CPU = round2(pcts[0])
	}
	if perCore, err := cpu.Percent(0, true); err == nil && len(perCore) > 0 {
		s.PerCPU = make([]float64, len(perCore))
		for i, p := range perCore {
			s.PerCPU[i] = round2(p)
		}
	}
	if vm, err := mem.VirtualMemory(); err == nil {
		s.RAM = Usage{Used: vm.Used, Total: vm.Total, Pct: round2(vm.UsedPercent)}
	}
	if sw, err := mem.SwapMemory(); err == nil {
		s.Swap = Usage{Used: sw.Used, Total: sw.Total, Pct: round2(sw.UsedPercent)}
	}
	if du, err := disk.Usage(c.mountpoint); err == nil {
		s.Disk = Usage{Used: du.Used, Total: du.Total, Pct: round2(du.UsedPercent)}
	}
	return s
}

// Run menjalankan loop sampling sampai ctx selesai. Cadence adaptif berbasis jumlah
// subscriber SSE: sampling cepat (interval) saat ada penonton (desktop terbuka), melambat
// ke idleInterval saat 0 subscriber — hemat wakeup tapi history SQLite tetap terisi kasar.
// Transisi 0->1 responsif via channel wake (upshift eager); downshift 1->0 lazy di tick
// berikutnya. persist dipanggil tiap persistEvery (boleh nil kalau tanpa DB).
func (c *Collector) Run(ctx context.Context, interval, idleInterval, persistEvery time.Duration, persist func(Sample)) {
	c.primeCPU()

	// Mode awal: idle kalau boot tanpa penonton (umumnya benar saat daemon start).
	cur := idleInterval
	if c.subCount() > 0 {
		cur = interval
	}
	ticker := time.NewTicker(cur)
	defer ticker.Stop()

	var lastPersist time.Time
	for {
		select {
		case <-ctx.Done():
			return

		case <-c.wake:
			// Edge 0->1: browser connect. Guard token basi (subscriber sudah pergi lagi).
			if c.subCount() == 0 {
				continue
			}
			if cur != interval {
				// Re-prime supaya sample cepat pertama = delta ~interval, bukan spike palsu
				// dari gap idle. Sengaja TIDAK sampling di sini: window CPU ~0 sehabis prime
				// akan menghasilkan angka sampah — biar tick cepat berikutnya yang bersih.
				c.primeCPU()
				cur = interval
				ticker.Reset(interval) // hanya goroutine Run yang memanggil Reset
			}

		case <-ticker.C:
			s := c.sample()
			c.store(s)
			c.broadcast(s)
			if persist != nil && time.Since(lastPersist) >= persistEvery {
				persist(s)
				lastPersist = time.Now()
			}
			// Pilih cadence berdasarkan penonton saat ini (downshift/upshift lazy).
			want := idleInterval
			if c.subCount() > 0 {
				want = interval
			}
			if want != cur {
				cur = want
				ticker.Reset(want)
			}
		}
	}
}

func (c *Collector) store(s Sample) {
	c.mu.Lock()
	c.latest = s
	c.hasData = true
	c.ring = append(c.ring, s)
	if len(c.ring) > c.histSize {
		c.ring = c.ring[len(c.ring)-c.histSize:]
	}
	c.mu.Unlock()
}

func (c *Collector) Latest() (Sample, bool) {
	c.mu.RLock()
	defer c.mu.RUnlock()
	return c.latest, c.hasData
}

func (c *Collector) History() []Sample {
	c.mu.RLock()
	defer c.mu.RUnlock()
	out := make([]Sample, len(c.ring))
	copy(out, c.ring)
	return out
}

// Subscribe mengembalikan channel yang menerima tiap Sample baru (untuk SSE).
func (c *Collector) Subscribe() chan Sample {
	ch := make(chan Sample, 8)
	c.subMu.Lock()
	c.subs[ch] = struct{}{}
	n := len(c.subs)
	c.subMu.Unlock()
	if n == 1 {
		// Edge 0->1: bangunkan Run agar naik ke cadence cepat tanpa nunggu tick idle.
		// Non-blocking: kalau token sudah pending, Run akan re-cek subCount() saat konsumsi.
		select {
		case c.wake <- struct{}{}:
		default:
		}
	}
	return ch
}

func (c *Collector) Unsubscribe(ch chan Sample) {
	c.subMu.Lock()
	if _, ok := c.subs[ch]; ok {
		delete(c.subs, ch)
		close(ch)
	}
	c.subMu.Unlock()
}

// broadcast mengirim sample ke semua subscriber tanpa blocking (drop kalau
// subscriber lambat — mencegah satu klien lambat menahan loop).
func (c *Collector) broadcast(s Sample) {
	c.subMu.Lock()
	for ch := range c.subs {
		select {
		case ch <- s:
		default:
		}
	}
	c.subMu.Unlock()
}

func round2(f float64) float64 {
	if math.IsNaN(f) || math.IsInf(f, 0) {
		return 0
	}
	return math.Round(f*100) / 100
}
