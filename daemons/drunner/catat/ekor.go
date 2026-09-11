package catat

import (
	"bytes"
	"context"
	"io"
	"os"
	"time"
)

// Ekor membaca berkas log dari posisi terakhir dan memancarkan baris barunya.
// Ia membaca dari LUAR proses anak, jadi ia tetap bekerja untuk proses yang
// diadopsi kembali sesudah runner restart — pipe tak bisa melakukan itu.
type Ekor struct {
	path   string
	posisi int64
	sisa   []byte
}

func NewEkor(path string, dariAwal bool) *Ekor {
	e := &Ekor{path: path}
	if !dariAwal {
		if st, err := os.Stat(path); err == nil {
			e.posisi = st.Size()
		}
	}
	return e
}

// Ulang mengembalikan posisi baca ke awal berkas.
//
// Dipanggil pemilik berkas SESUDAH ia merotasi. Pemberitahuan eksplisit ini
// perlu karena menebak rotasi dari ukuran berkas TIDAK cukup: berkas yang
// dipotong lalu ditulisi lagi sampai kebetulan seukuran posisi baca lama
// terlihat persis seperti berkas yang tak berubah, dan baris di dalamnya
// dilewati tanpa satu galat pun. Perbandingan ukuran di Baca() tetap ada
// sebagai jaring kedua untuk pemotongan yang datang dari luar proses ini
// (mis. seseorang menjalankan logrotate sendiri).
func (e *Ekor) Ulang() {
	e.posisi = 0
	e.sisa = nil
}

// Baca menarik baris yang belum terbaca.
//
// BATAS YANG DINYATAKAN: Ekor TIDAK aman dipakai dua goroutine sekaligus.
// Pemakainya (UnitLog) sengaja menariknya dari SATU goroutine yang juga yang
// merotasi — supaya "tarik sisa, rotasi, ulang posisi" jadi satu urutan yang
// tak bisa disela, bukan tiga langkah yang saling berkejaran.
func (e *Ekor) Baca() []string {
	st, err := os.Stat(e.path)
	if err != nil {
		return nil
	}
	if st.Size() < e.posisi {
		e.posisi = 0
		e.sisa = nil
	}
	if st.Size() == e.posisi {
		return nil
	}

	f, err := os.Open(e.path)
	if err != nil {
		return nil
	}
	defer f.Close()

	if _, err := f.Seek(e.posisi, io.SeekStart); err != nil {
		return nil
	}
	buf, err := io.ReadAll(f)
	if err != nil {
		return nil
	}
	e.posisi += int64(len(buf))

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

// Jalan memancarkan baris baru sampai ctx dibatalkan.
func (e *Ekor) Jalan(ctx context.Context, jeda time.Duration, terima func(string)) {
	t := time.NewTicker(jeda)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			for _, b := range e.Baca() {
				terima(b)
			}
		}
	}
}
