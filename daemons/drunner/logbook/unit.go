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

// UnitLog joins a unit's two files (stdout and stderr) with the ring of last lines and its
// broadcasting.
type UnitLog struct {
	Slug string

	Out *LogFile
	Err *LogFile

	cincin *Ring
	siaran *Broadcast

	mu    sync.Mutex
	batal context.CancelFunc
}

// Open prepares one unit's log files under dirLog.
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

// Watch starts the tail readers for both streams plus the rotation checker. Called once per
// unit, and safe to call again (the previous one is stopped).
//
// ONE goroutine handles both. Reading in one goroutine and rotating in another turns "drain
// the remainder, rotate, reset the position" into three steps that can interrupt each other
// — and lines passing through that gap are lost without trace, at precisely the moment
// someone most needs to read them.
func (l *UnitLog) Watch(ukuranMaks int64, simpan int) {
	l.mu.Lock()
	if l.batal != nil {
		l.batal()
	}
	ctx, batal := context.WithCancel(context.Background())
	l.batal = batal
	l.mu.Unlock()

	// Begin at the END of the file, not the start: existing log content is history, and
	// rebroadcasting it every time the runner comes up would read as a unit that has just
	// emitted all of it again.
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
				// The remainder is drained first (just above), then the file is
				// rotated, then the position is reset. That order is what keeps the
				// last lines before a rotation reaching the panel.
				if _, err := a.berkas.Rotate(simpan); err != nil {
					// A failed rotation is NOT swallowed: a file that fails to rotate
					// grows until the disk is full, and from outside that looks exactly
					// like "has not reached the threshold yet".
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

// Record inserts a line from the runner itself (not from the unit) into the same stream, so
// the reason for a restart reads alongside the unit output that caused it.
//
// The line is only WRITTEN to the file; what emits it to the ring and the broadcast remains
// the tail reader, so no line ever appears twice.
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
