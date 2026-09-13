// Package record mengurus keluaran unit: berkas log, rotasinya, dan penyiaran
// baris baru ke viewer.
//
// KENAPA fd BERKAS, BUKAN PIPE. Supervisor biasanya memberi anaknya pipe
// supaya bisa membaca keluarannya baris demi baris. Di sini tidak bisa: begitu
// runner mati dan anaknya diadopsi kembali oleh runner berikutnya, pipe-nya
// ikut mati bersama proses lama dan log unit itu senyap selamanya — tepat pada
// keadaan yang paling perlu dibaca orang. Karena itu anak menulis langsung ke
// fd berkas yang diwarisi (sama seperti StandardOutPath launchd), dan runner
// membaca berkas itu dari luar.
//
// BATAS YANG DINYATAKAN: konsekuensinya rotasi harus copy-truncate, dan
// copy-truncate punya balapan yang tak bisa dihilangkan — baris yang ditulis
// anak antara penyalinan dan pemotongan hilang. Yang dijamin di sini: isi lama
// tersimpan di berkas .1 dan berkas utama tidak tumbuh tanpa batas. Yang TIDAK
// dijamin: nol baris hilang saat rotasi.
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

// LogFile adalah satu berkas log milik satu aliran satu unit.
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
		return nil, fmt.Errorf("buka log %s: %w", path, err)
	}
	return &LogFile{path: path, f: f}, nil
}

func (b *LogFile) Path() string { return b.path }

// File adalah fd yang diwariskan ke anak. Karena dibuka O_APPEND, penulisan
// anak selalu jatuh di ujung berkas — termasuk sesudah berkasnya dipotong.
func (b *LogFile) File() *os.File { return b.f }

func (b *LogFile) Size() int64 {
	st, err := os.Stat(b.path)
	if err != nil {
		return 0
	}
	return st.Size()
}

// Rotate menggeser .1 -> .2 -> ... lalu menyalin isi berkas utama ke .1 dan
// memotongnya. Mengembalikan false kalau tak ada yang dirotasi.
func (b *LogFile) Rotate(simpan int) (bool, error) {
	b.mu.Lock()
	defer b.mu.Unlock()

	if simpan <= 0 {
		// keep: 0 berarti "jangan simpan salinan" — berkasnya cukup dipotong.
		if err := os.Truncate(b.path, 0); err != nil {
			return false, err
		}
		return true, nil
	}

	// Yang paling tua dibuang lebih dulu; kalau tidak, penggeseran menimpanya
	// satu per satu dan berkas terakhir tak pernah benar-benar hilang.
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
