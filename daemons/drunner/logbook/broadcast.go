package logbook

import (
	"sync"
	"time"
)

type Line struct {
	Slug   string    `json:"slug"`
	Stream Stream    `json:"aliran"`
	Teks   string    `json:"teks"`
	Waktu  time.Time `json:"time"`
}

// Ring keeps a unit's last lines in memory so `logs --tail` and anyone opening the panel
// need not read the file from the start.
type Ring struct {
	mu    sync.Mutex
	isi   []Line
	muat  int
	next  int
	penuh bool
}

func NewRing(muat int) *Ring {
	if muat <= 0 {
		muat = 200
	}
	return &Ring{isi: make([]Line, muat), muat: muat}
}

func (c *Ring) Add(b Line) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.isi[c.next] = b
	c.next = (c.next + 1) % c.muat
	if c.next == 0 {
		c.penuh = true
	}
}

func (c *Ring) Get(n int) []Line {
	c.mu.Lock()
	defer c.mu.Unlock()

	total := c.next
	if c.penuh {
		total = c.muat
	}
	if n <= 0 || n > total {
		n = total
	}
	out := make([]Line, 0, n)
	for i := total - n; i < total; i++ {
		idx := i
		if c.penuh {
			idx = (c.next + i) % c.muat
		}
		out = append(out, c.isi[idx])
	}
	return out
}

// --- broadcasting ---

const viewerBuffer = 64

type viewer struct {
	mu    sync.Mutex
	ch    chan Line
	tutup bool
}

// send drops a lagging viewer instead of blocking the writer.
//
// The "already closed?" check sits INSIDE the same mutex that closes the channel. Without
// that, a viewer whose goroutine has just closed is still registered when the next
// broadcast goes by, and `send on closed channel` panics the broadcasting goroutine — a
// panic in a goroutine cannot be recovered by its caller, so one slow panel would take
// down the WHOLE runner.
func (p *viewer) send(b Line) {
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

func (p *viewer) forceClose() {
	p.mu.Lock()
	defer p.mu.Unlock()
	if !p.tutup {
		p.tutup = true
		close(p.ch)
	}
}

type Broadcast struct {
	mu     sync.Mutex
	viewer map[*viewer]struct{}
}

func NewBroadcast() *Broadcast {
	return &Broadcast{viewer: map[*viewer]struct{}{}}
}

func (s *Broadcast) Subscribe() (<-chan Line, func()) {
	p := &viewer{ch: make(chan Line, viewerBuffer)}
	s.mu.Lock()
	s.viewer[p] = struct{}{}
	s.mu.Unlock()

	return p.ch, func() {
		s.mu.Lock()
		delete(s.viewer, p)
		s.mu.Unlock()
		p.forceClose()
	}
}

func (s *Broadcast) Send(b Line) {
	s.mu.Lock()
	daftar := make([]*viewer, 0, len(s.viewer))
	for p := range s.viewer {
		daftar = append(daftar, p)
	}
	s.mu.Unlock()

	for _, p := range daftar {
		p.send(b)
	}
}

func (s *Broadcast) Count() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return len(s.viewer)
}
