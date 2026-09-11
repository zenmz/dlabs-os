package catat

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

// BATAS YANG DINYATAKAN: rotasi di sini copy-truncate, dan copy-truncate punya
// balapan yang tak bisa dihilangkan — baris yang ditulis anak antara penyalinan
// dan pemotongan hilang. Tak satu pun uji di berkas ini menjanjikan "nol baris
// hilang"; yang dijamin adalah isi lama tersimpan, batas simpan ditegakkan, dan
// pembacanya pulih sesudah berkasnya menyusut.

func berkasUji(t *testing.T) *Berkas {
	t.Helper()
	b, err := BukaBerkas(filepath.Join(t.TempDir(), "uji.log"))
	if err != nil {
		t.Fatalf("buka berkas: %v", err)
	}
	t.Cleanup(func() { b.Tutup() })
	return b
}

func TestRotasiMenyimpanIsiLamaDanMengosongkanYangBaru(t *testing.T) {
	b := berkasUji(t)
	fmt.Fprintln(b.File(), "baris lama")

	if _, err := b.Rotasi(3); err != nil {
		t.Fatalf("rotasi: %v", err)
	}

	lama, err := os.ReadFile(b.Path() + ".1")
	if err != nil {
		t.Fatalf("berkas .1 tak dibuat: %v", err)
	}
	if !strings.Contains(string(lama), "baris lama") {
		t.Fatalf(".1 tak memuat isi lama: %q", lama)
	}
	if b.Ukuran() != 0 {
		t.Fatalf("berkas utama tidak dipotong: %d byte", b.Ukuran())
	}
}

func TestPenulisanSesudahRotasiTetapMendarat(t *testing.T) {
	// Inti dari memilih O_APPEND: fd yang dipegang anak tetap sah sesudah
	// berkasnya dipotong. Tanpa O_APPEND, penulisan berikutnya jatuh di offset
	// lama dan berkasnya jadi lubang nol sepanjang isi yang sudah dibuang.
	b := berkasUji(t)
	fmt.Fprintln(b.File(), strings.Repeat("x", 500))
	if _, err := b.Rotasi(2); err != nil {
		t.Fatalf("rotasi: %v", err)
	}
	fmt.Fprintln(b.File(), "sesudah rotasi")

	isi, _ := os.ReadFile(b.Path())
	if !strings.Contains(string(isi), "sesudah rotasi") {
		t.Fatalf("penulisan sesudah rotasi hilang: %q", isi)
	}
	if len(isi) > 100 {
		t.Fatalf("berkas membesar lagi seukuran isi lama (%d byte) — offset tak ikut turun", len(isi))
	}
}

func TestBatasSimpanDitegakkanDanYangTertuaDibuang(t *testing.T) {
	b := berkasUji(t)
	for i := 1; i <= 5; i++ {
		fmt.Fprintf(b.File(), "putaran %d\n", i)
		if _, err := b.Rotasi(2); err != nil {
			t.Fatalf("rotasi %d: %v", i, err)
		}
	}
	if _, err := os.Stat(b.Path() + ".3"); err == nil {
		t.Fatal("berkas .3 ada padahal keep=2 — disk akan penuh diam-diam")
	}
	// Dan yang tersisa harus yang TERBARU, bukan yang tertua: rotasi yang
	// menyimpan salinan pertama selamanya sama saja dengan tak berotasi.
	isi, _ := os.ReadFile(b.Path() + ".1")
	if !strings.Contains(string(isi), "putaran 5") {
		t.Fatalf(".1 bukan yang terbaru: %q", isi)
	}
}

func TestEkorPulihDariPemotonganLuarLewatUkuran(t *testing.T) {
	// Jaring kedua: pemotongan yang TIDAK lewat Rotasi (mis. seseorang
	// menjalankan logrotate sendiri, atau berkasnya dikosongkan tangan) tetap
	// harus terdeteksi, walau tak ada yang memanggil Ulang().
	b := berkasUji(t)
	e := NewEkor(b.Path(), true)

	fmt.Fprintln(b.File(), strings.Repeat("a", 200))
	if got := e.Baca(); len(got) != 1 {
		t.Fatalf("baca pertama = %v", got)
	}
	if err := os.Truncate(b.Path(), 0); err != nil {
		t.Fatalf("truncate: %v", err)
	}
	fmt.Fprintln(b.File(), "pendek")

	got := e.Baca()
	if len(got) != 1 || got[0] != "pendek" {
		t.Fatalf("pemotongan dari luar tak terdeteksi: %v", got)
	}
}

func TestEkorPulihSesudahBerkasDipotong(t *testing.T) {
	// Pembaca yang menyimpan posisi baca akan selamanya menunggu di posisi yang
	// lebih besar dari ukuran berkas: log berhenti mengalir tanpa satu galat
	// pun, dan panelnya terlihat seperti unit yang berhenti bekerja.
	b := berkasUji(t)
	e := NewEkor(b.Path(), true)

	fmt.Fprintln(b.File(), "sebelum")
	if got := e.Baca(); len(got) != 1 || got[0] != "sebelum" {
		t.Fatalf("baca pertama = %v", got)
	}

	// Urutan yang sama dengan yang dipakai UnitLog: rotasi lalu Ulang().
	// Menebak rotasi dari ukuran berkas TIDAK cukup — di sini isi barunya
	// kebetulan sepanjang isi lama, jadi ukurannya kembali persis ke posisi
	// baca dan berkasnya terlihat seperti tak pernah berubah.
	if _, err := b.Rotasi(1); err != nil {
		t.Fatalf("rotasi: %v", err)
	}
	e.Ulang()
	fmt.Fprintln(b.File(), "sesudah")

	got := e.Baca()
	if len(got) != 1 || got[0] != "sesudah" {
		t.Fatalf("ekor tak pulih sesudah pemotongan: %v", got)
	}
}

func TestEkorMenahanBarisYangBelumUtuh(t *testing.T) {
	b := berkasUji(t)
	e := NewEkor(b.Path(), true)

	fmt.Fprint(b.File(), "seten")
	if got := e.Baca(); len(got) != 0 {
		t.Fatalf("baris tanpa newline sudah dipancarkan: %v", got)
	}
	fmt.Fprint(b.File(), "gah\n")
	if got := e.Baca(); len(got) != 1 || got[0] != "setengah" {
		t.Fatalf("baris tak disambung: %v", got)
	}
}

func TestCincinMengembalikanYangTerbaruDalamUrutan(t *testing.T) {
	c := NewCincin(3)
	for i := 1; i <= 5; i++ {
		c.Tambah(Baris{Teks: fmt.Sprint(i)})
	}
	got := c.Ambil(0)
	if len(got) != 3 {
		t.Fatalf("muat cincin tak ditegakkan: %d", len(got))
	}
	if got[0].Teks != "3" || got[2].Teks != "5" {
		t.Fatalf("urutan/isi salah: %v %v %v", got[0].Teks, got[1].Teks, got[2].Teks)
	}
}

func TestCincinBelumPenuhTakMengembalikanBarisKosong(t *testing.T) {
	c := NewCincin(10)
	c.Tambah(Baris{Teks: "satu"})
	got := c.Ambil(5)
	if len(got) != 1 || got[0].Teks != "satu" {
		t.Fatalf("cincin setengah isi = %v", got)
	}
}

func TestPenontonTertinggalDitutup_BukanMemblokirPenyiar(t *testing.T) {
	s := NewSiaran()
	ch, lepas := s.Langgan()
	defer lepas()

	// Tak ada yang membaca ch. Penyiar TIDAK boleh menggantung.
	selesai := make(chan struct{})
	go func() {
		defer close(selesai)
		for i := 0; i < bufferPenonton*4; i++ {
			s.Kirim(Baris{Teks: fmt.Sprint(i)})
		}
	}()

	select {
	case <-selesai:
	case <-time.After(3 * time.Second):
		t.Fatal("penyiar memblokir pada penonton yang tak membaca — satu panel lambat menghentikan seluruh runner")
	}

	// Kanal yang tertinggal harus TERTUTUP, supaya pembacanya tahu ia diputus
	// alih-alih menunggu selamanya baris yang tak akan datang.
	for range ch {
	}
}

func TestSiaranTakPanikSaatPenontonDilepasBersamaan(t *testing.T) {
	// Panik di goroutine tak bisa ditangkap pemanggilnya: satu "send on closed
	// channel" menjatuhkan SELURUH runner. Yang mencegahnya adalah pemeriksaan
	// tutup di dalam mutex yang sama dengan yang menutup kanalnya — dan itu
	// hanya bisa dibuktikan dengan menabrakkannya berulang.
	s := NewSiaran()
	var wg sync.WaitGroup

	for i := 0; i < 40; i++ {
		_, lepas := s.Langgan()
		wg.Add(2)
		go func() { defer wg.Done(); lepas() }()
		go func() { defer wg.Done(); s.Kirim(Baris{Teks: "x"}) }()
	}
	wg.Wait()

	if n := s.Jumlah(); n != 0 {
		t.Fatalf("penonton tersisa sesudah semuanya dilepas: %d", n)
	}
}
