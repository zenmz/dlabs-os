// Package logbook handles unit output: the log files, their rotation, and broadcasting new
// lines to viewers.
//
// WHY FILE DESCRIPTORS, NOT PIPES. A supervisor normally hands its child a pipe so it can
// read the output line by line. That is not possible here: once the runner dies and its
// child is adopted back by the next runner, the pipe dies with the old process and that
// unit's log goes silent forever — at exactly the moment someone most needs to read it. So
// the child writes straight into an inherited file descriptor (the same way launchd's
// StandardOutPath does), and the runner reads that file from outside.
//
// STATED LIMIT: the consequence is that rotation must be copy-truncate, and copy-truncate
// carries a race that cannot be removed — lines the child writes between the copy and the
// truncate are lost. What is guaranteed here: the old content is kept in the .1 file and the
// main file does not grow without bound. What is NOT guaranteed: zero lines lost on
// rotation.
package logbook

import (
	"fmt"
	"io"
	"os"
	"path/filepath"
	"sync"
)

type Stream string

const (
	Keluar Stream = "out"
	Galat  Stream = "err"
)

// LogFile is one log file belonging to one stream of one unit.
type LogFile struct {
	mu   sync.Mutex
	path string
	f    *os.File
}

func OpenLogFile(path string) (*LogFile, error) {
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return nil, err
	}
	f, err := os.OpenFile(path, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o644)
	if err != nil {
		return nil, fmt.Errorf("open log %s: %w", path, err)
	}
	return &LogFile{path: path, f: f}, nil
}

func (b *LogFile) Path() string { return b.path }

// File is the descriptor inherited by the child. Because it is opened O_APPEND the child's
// writes always land at the end of the file — including after the file has been truncated.
func (b *LogFile) File() *os.File { return b.f }

func (b *LogFile) Size() int64 {
	st, err := os.Stat(b.path)
	if err != nil {
		return 0
	}
	return st.Size()
}

// Rotate shifts .1 -> .2 -> ... then copies the main file's content into .1 and truncates
// it. Returns false when nothing was rotated.
func (b *LogFile) Rotate(simpan int) (bool, error) {
	b.mu.Lock()
	defer b.mu.Unlock()

	if simpan <= 0 {
		// keep: 0 means "keep no copy" — truncating the file is enough.
		if err := os.Truncate(b.path, 0); err != nil {
			return false, err
		}
		return true, nil
	}

	// The oldest is dropped first; otherwise the shift overwrites them one by one and the
	// last file never actually disappears.
	_ = os.Remove(fmt.Sprintf("%s.%d", b.path, simpan))
	for i := simpan - 1; i >= 1; i-- {
		lama := fmt.Sprintf("%s.%d", b.path, i)
		if _, err := os.Stat(lama); err != nil {
			continue
		}
		if err := os.Rename(lama, fmt.Sprintf("%s.%d", b.path, i+1)); err != nil {
			return false, err
		}
	}

	src, err := os.Open(b.path)
	if err != nil {
		return false, err
	}
	dst, err := os.OpenFile(b.path+".1", os.O_CREATE|os.O_WRONLY|os.O_TRUNC, 0o644)
	if err != nil {
		src.Close()
		return false, err
	}
	_, cerr := io.Copy(dst, src)
	src.Close()
	dst.Close()
	if cerr != nil {
		return false, cerr
	}

	if err := os.Truncate(b.path, 0); err != nil {
		return false, err
	}
	return true, nil
}

func (b *LogFile) CloseAll() error {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.f == nil {
		return nil
	}
	err := b.f.Close()
	b.f = nil
	return err
}
