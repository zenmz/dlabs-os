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

// Sample is one host metrics snapshot at a point in time.
type Sample struct {
	TS     int64     `json:"ts"` // unix seconds
	CPU    float64   `json:"cpu_pct"`
	PerCPU []float64 `json:"per_cpu_pct,omitempty"` // per-core utilization %, index = core number
	RAM    Usage     `json:"ram"`
	Swap   Usage     `json:"swap"`
	Disk   Usage     `json:"disk"`
}

// Usage covers both RAM and disk (bytes + percent).
type Usage struct {
	Used  uint64  `json:"used"`
	Total uint64  `json:"total"`
	Pct   float64 `json:"pct"`
}

// Collector keeps an in-memory ring buffer plus pub/sub for SSE.
type Collector struct {
	mountpoint string
	histSize   int

	mu      sync.RWMutex
	ring    []Sample
	latest  Sample
	hasData bool

	subMu sync.Mutex
	subs  map[chan Sample]struct{}
	wake  chan struct{} // cap 1: edge 0->1 signal from Subscribe to Run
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

// primeCPU resets the cpu.Percent delta baseline; percpu=false and percpu=true keep separate
// gopsutil state, so both must be primed for the next read to cover the right window.
func (c *Collector) primeCPU() {
	_, _ = cpu.Percent(0, false)
	_, _ = cpu.Percent(0, true)
}

// subCount returns the active SSE subscriber count.
func (c *Collector) subCount() int {
	c.subMu.Lock()
	n := len(c.subs)
	c.subMu.Unlock()
	return n
}

// sample reads CPU/RAM/disk once; cpu.Percent(0,...) is non-blocking and returns the delta since the previous call.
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

// Run samples until ctx is done: fast cadence while SSE subscribers exist, idleInterval otherwise.
// Upshift is eager via the wake channel; downshift is lazy on the next tick. persist may be nil.
func (c *Collector) Run(ctx context.Context, interval, idleInterval, persistEvery time.Duration, persist func(Sample)) {
	c.primeCPU()

	// start idle: usually no viewers at daemon boot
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
			// edge 0->1: browser connected; guard against a stale token (subscriber already left)
			if c.subCount() == 0 {
				continue
			}
			if cur != interval {
				// re-prime so the first fast sample is a ~interval delta, not an idle-gap spike;
				// do not sample here: the CPU window right after priming would be garbage
				c.primeCPU()
				cur = interval
				ticker.Reset(interval) // only the Run goroutine calls Reset
			}

		case <-ticker.C:
			s := c.sample()
			c.store(s)
			c.broadcast(s)
			if persist != nil && time.Since(lastPersist) >= persistEvery {
				persist(s)
				lastPersist = time.Now()
			}
			// pick cadence from current viewers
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

// Subscribe returns a channel receiving every new Sample (for SSE).
func (c *Collector) Subscribe() chan Sample {
	ch := make(chan Sample, 8)
	c.subMu.Lock()
	c.subs[ch] = struct{}{}
	n := len(c.subs)
	c.subMu.Unlock()
	if n == 1 {
		// edge 0->1: wake Run to the fast cadence without waiting for an idle tick
		// non-blocking: if a token is already pending, Run re-checks subCount() on consume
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

// broadcast sends to all subscribers without blocking; a slow subscriber drops the sample.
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
