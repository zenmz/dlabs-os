package logbook

import (
	"bytes"
	"context"
	"io"
	"os"
	"time"
)

// Tail reads a log file from the last position and emits its new lines. It reads from
// OUTSIDE the child process, so it keeps working for a process adopted back after a runner
// restart — a pipe cannot do that.
type Tail struct {
	path     string
	position int64
	sisa     []byte
}

func NewTail(path string, dariAwal bool) *Tail {
	e := &Tail{path: path}
	if !dariAwal {
		if st, err := os.Stat(path); err == nil {
			e.position = st.Size()
		}
	}
	return e
}

// Repeat returns the read position to the start of the file.
//
// Called by the file's owner AFTER it rotates. This explicit notification is needed because
// inferring rotation from file size is NOT enough: a file truncated and then written again
// until it happens to match the old read position looks exactly like a file that never
// changed, and the lines inside it are skipped without a single error. The size comparison
// in Read() remains as a second net for truncation coming from outside this process (someone
// running their own logrotate, say).
func (e *Tail) Repeat() {
	e.position = 0
	e.sisa = nil
}

// Read pulls the lines not yet read.
//
// STATED LIMIT: Tail is NOT safe for two goroutines at once. Its user (UnitLog) deliberately
// drives it from ONE goroutine, the same one that rotates — so that "drain the remainder,
// rotate, reset the position" is a single uninterruptible sequence rather than three steps
// racing each other.
func (e *Tail) Read() []string {
	st, err := os.Stat(e.path)
	if err != nil {
		return nil
	}
	if st.Size() < e.position {
		e.position = 0
		e.sisa = nil
	}
	if st.Size() == e.position {
		return nil
	}

	f, err := os.Open(e.path)
	if err != nil {
		return nil
	}
	defer f.Close()

	if _, err := f.Seek(e.position, io.SeekStart); err != nil {
		return nil
	}
	buf, err := io.ReadAll(f)
	if err != nil {
		return nil
	}
	e.position += int64(len(buf))

	data := append(e.sisa, buf...)
	bagian := bytes.Split(data, []byte("\n"))
	// The last chunk is not necessarily a whole line — it is held back until its newline
	// arrives, so a line is never split in two in the panel.
	e.sisa = bagian[len(bagian)-1]

	out := make([]string, 0, len(bagian)-1)
	for _, b := range bagian[:len(bagian)-1] {
		out = append(out, string(bytes.TrimRight(b, "\r")))
	}
	return out
}

// Running emits new lines until ctx is cancelled.
func (e *Tail) Running(ctx context.Context, jeda time.Duration, terima func(string)) {
	t := time.NewTicker(jeda)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			for _, b := range e.Read() {
				terima(b)
			}
		}
	}
}
