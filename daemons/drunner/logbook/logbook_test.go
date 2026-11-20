package logbook

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

// STATED LIMIT: rotation here is copy-truncate, and copy-truncate carries a race that cannot
// be removed — lines the child writes between the copy and the truncate are lost. Not one
// test in this file promises "zero lines lost"; what is guaranteed is that old content is
// kept, the retention limit is enforced, and the reader recovers after the file shrinks.

func testFile(t *testing.T) *LogFile {
	t.Helper()
	b, err := OpenLogFile(filepath.Join(t.TempDir(), "uji.log"))
	if err != nil {
		t.Fatalf("open file: %v", err)
	}
	t.Cleanup(func() { b.CloseAll() })
	return b
}

func TestRotationKeepsOldContentAndEmptiesTheNew(t *testing.T) {
	b := testFile(t)
	fmt.Fprintln(b.File(), "old line")

	if _, err := b.Rotate(3); err != nil {
		t.Fatalf("rotasi: %v", err)
	}

	lama, err := os.ReadFile(b.Path() + ".1")
	if err != nil {
		t.Fatalf("file .1 was not created: %v", err)
	}
	if !strings.Contains(string(lama), "old line") {
		t.Fatalf(".1 does not hold the old content: %q", lama)
	}
	if b.Size() != 0 {
		t.Fatalf("main file was not truncated: %d bytes", b.Size())
	}
}

func TestWritesAfterRotationStillLand(t *testing.T) {
	// The whole point of choosing O_APPEND: the descriptor the child holds stays valid after
	// the file is truncated. Without O_APPEND the next write lands at the old offset and the
	// file becomes a hole of zeros as long as the content just discarded.
	b := testFile(t)
	fmt.Fprintln(b.File(), strings.Repeat("x", 500))
	if _, err := b.Rotate(2); err != nil {
		t.Fatalf("rotasi: %v", err)
	}
	fmt.Fprintln(b.File(), "after rotation")

	isi, _ := os.ReadFile(b.Path())
	if !strings.Contains(string(isi), "after rotation") {
		t.Fatalf("write after rotation lost: %q", isi)
	}
	if len(isi) > 100 {
		t.Fatalf("file grew back to the size of the old content (%d bytes) — the offset did not drop", len(isi))
	}
}

func TestRetentionLimitEnforcedAndOldestDropped(t *testing.T) {
	b := testFile(t)
	for i := 1; i <= 5; i++ {
		fmt.Fprintf(b.File(), "round %d\n", i)
		if _, err := b.Rotate(2); err != nil {
			t.Fatalf("rotasi %d: %v", i, err)
		}
	}
	if _, err := os.Stat(b.Path() + ".3"); err == nil {
		t.Fatal("file .3 exists although keep=2 — the disk would fill silently")
	}
	// And what remains has to be the NEWEST, not the oldest: a rotation that keeps the first
	// copy forever is the same as not rotating at all.
	isi, _ := os.ReadFile(b.Path() + ".1")
	if !strings.Contains(string(isi), "round 5") {
		t.Fatalf(".1 is not the newest: %q", isi)
	}
}

func TestTailRecoversFromExternalTruncationViaSize(t *testing.T) {
	// The second net: a truncation that does NOT come through Rotate (someone running their
	// own logrotate, say, or emptying the file by hand) still has to be detected, even
	// though nothing called Repeat().
	b := testFile(t)
	e := NewTail(b.Path(), true)

	fmt.Fprintln(b.File(), strings.Repeat("a", 200))
	if got := e.Read(); len(got) != 1 {
		t.Fatalf("baca pertama = %v", got)
	}
	if err := os.Truncate(b.Path(), 0); err != nil {
		t.Fatalf("truncate: %v", err)
	}
	fmt.Fprintln(b.File(), "pendek")

	got := e.Read()
	if len(got) != 1 || got[0] != "pendek" {
		t.Fatalf("external truncation not detected: %v", got)
	}
}

func TestTailRecoversAfterFileTruncated(t *testing.T) {
	// A reader holding a saved read position would wait forever at a position beyond the
	// file's size: the log stops flowing without a single error, and the panel looks like a
	// unit that stopped working.
	b := testFile(t)
	e := NewTail(b.Path(), true)

	fmt.Fprintln(b.File(), "sebelum")
	if got := e.Read(); len(got) != 1 || got[0] != "sebelum" {
		t.Fatalf("baca pertama = %v", got)
	}

	// The same order UnitLog uses: rotate, then Repeat(). Inferring rotation from file size
	// is NOT enough — here the new content happens to be as long as the old, so the size
	// returns exactly to the read position and the file looks like it never changed.
	if _, err := b.Rotate(1); err != nil {
		t.Fatalf("rotasi: %v", err)
	}
	e.Repeat()
	fmt.Fprintln(b.File(), "sesudah")

	got := e.Read()
	if len(got) != 1 || got[0] != "sesudah" {
		t.Fatalf("tail did not recover after truncation: %v", got)
	}
}

func TestTailHoldsBackIncompleteLine(t *testing.T) {
	b := testFile(t)
	e := NewTail(b.Path(), true)

	fmt.Fprint(b.File(), "seten")
	if got := e.Read(); len(got) != 0 {
		t.Fatalf("line without newline was already emitted: %v", got)
	}
	fmt.Fprint(b.File(), "gah\n")
	if got := e.Read(); len(got) != 1 || got[0] != "setengah" {
		t.Fatalf("line was not joined: %v", got)
	}
}

func TestRingReturnsNewestInOrder(t *testing.T) {
	c := NewRing(3)
	for i := 1; i <= 5; i++ {
		c.Add(Line{Teks: fmt.Sprint(i)})
	}
	got := c.Get(0)
	if len(got) != 3 {
		t.Fatalf("ring capacity not enforced: %d", len(got))
	}
	if got[0].Teks != "3" || got[2].Teks != "5" {
		t.Fatalf("wrong order/content: %v %v %v", got[0].Teks, got[1].Teks, got[2].Teks)
	}
}

func TestPartlyFilledRingReturnsNoEmptyLines(t *testing.T) {
	c := NewRing(10)
	c.Add(Line{Teks: "one"})
	got := c.Get(5)
	if len(got) != 1 || got[0].Teks != "one" {
		t.Fatalf("half-full ring = %v", got)
	}
}

func TestLaggingViewerClosed_NotBlockingBroadcaster(t *testing.T) {
	s := NewBroadcast()
	ch, lepas := s.Subscribe()
	defer lepas()

	// Nothing reads ch. The broadcaster must NOT hang.
	selesai := make(chan struct{})
	go func() {
		defer close(selesai)
		for i := 0; i < viewerBuffer*4; i++ {
			s.Send(Line{Teks: fmt.Sprint(i)})
		}
	}()

	select {
	case <-selesai:
	case <-time.After(3 * time.Second):
		t.Fatal("broadcaster blocked on a viewer that does not read — one slow panel would stall the whole runner")
	}

	// A lagging channel has to be CLOSED, so its reader knows it was cut off rather than
	// waiting forever for lines that will never come.
	for range ch {
	}
}

func TestBroadcastDoesNotPanicOnConcurrentViewerRelease(t *testing.T) {
	// A panic in a goroutine cannot be recovered by its caller: one "send on closed channel"
	// takes down the WHOLE runner. What prevents it is the closed check inside the same mutex
	// that closes the channel — and that can only be proven by colliding them repeatedly.
	s := NewBroadcast()
	var wg sync.WaitGroup

	for i := 0; i < 40; i++ {
		_, lepas := s.Subscribe()
		wg.Add(2)
		go func() { defer wg.Done(); lepas() }()
		go func() { defer wg.Done(); s.Send(Line{Teks: "x"}) }()
	}
	wg.Wait()

	if n := s.Count(); n != 0 {
		t.Fatalf("viewer tersisa sesudah semuanya dilepas: %d", n)
	}
}
