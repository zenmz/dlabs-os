package logbook

import (
	"bytes"
	"context"
	"io"
	"os"
	"time"
)

// Tail membaca berkas log dari position terakhir dan memancarkan baris barunya.
// Ia membaca dari LUAR proses anak, jadi ia tetap bekerja untuk proses yang
// diadopsi kembali sesudah runner restart — pipe tak bisa melakukan itu.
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

// Repeat mengembalikan position baca ke awal berkas.
//
// Dipanggil pemilik berkas SESUDAH ia merotasi. Pemberitahuan eksplisit ini
// perlu karena menebak rotasi dari size berkas TIDAK cukup: berkas yang
// dipotong lalu ditulisi lagi sampai kebetulan seukuran position baca lama
// terlihat persis seperti berkas yang tak berubah, dan baris di dalamnya
// dilewati tanpa satu galat pun. Perbandingan size di Read() tetap ada
// sebagai jaring kedua untuk pemotongan yang datang dari luar proses ini
// (mis. seseorang menjalankan logrotate sendiri).
func (e *Tail) Repeat() {
	e.position = 0
	e.sisa = nil
}

// Read menarik baris yang belum terbaca.
//
// BATAS YANG DINYATAKAN: Tail TIDAK aman dipakai dua goroutine sekaligus.
// Pemakainya (UnitLog) sengaja menariknya dari SATU goroutine yang juga yang
// merotasi — supaya "tarik sisa, rotasi, ulang position" jadi satu urutan yang
// tak bisa disela, bukan tiga langkah yang saling berkejaran.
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
	// Potongan terakhir belum tentu baris utuh — ia ditahan sampai newline-nya
	// datang, supaya baris tak terbelah dua di panel.
	e.sisa = bagian[len(bagian)-1]

	out := make([]string, 0, len(bagian)-1)
	for _, b := range bagian[:len(bagian)-1] {
		out = append(out, string(bytes.TrimRight(b, "\r")))
	}
	return out
}

// Running memancarkan baris baru sampai ctx dibatalkan.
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
