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

// BATAS YANG DINYATAKAN: rotasi di sini copy-truncate, dan copy-truncate punya
// balapan yang tak bisa dihilangkan — baris yang ditulis anak antara penyalinan
// dan pemotongan hilang. Tak satu pun uji di berkas ini menjanjikan "nol baris
// hilang"; yang dijamin adalah isi lama tersimpan, batas simpan ditegakkan, dan
// pembacanya pulih sesudah berkasnya menyusut.

func testFile(t *testing.T) *LogFile {
	t.Helper()
	b, err := OpenLogFile(filepath.Join(t.TempDir(), "uji.log"))
	if err != nil {
		t.Fatalf("buka berkas: %v", err)
	}
	t.Cleanup(func() { b.CloseAll() })
	return b
}

func TestRotationKeepsOldContentAndEmptiesTheNew(t *testing.T) {
	b := testFile(t)
	fmt.Fprintln(b.File(), "baris lama")

	if _, err := b.Rotate(3); err != nil {
		t.Fatalf("rotasi: %v", err)
	}

	lama, err := os.ReadFile(b.Path() + ".1")
	if err != nil {
		t.Fatalf("berkas .1 tak dibuat: %v", err)
	}
	if !strings.Contains(string(lama), "baris lama") {
		t.Fatalf(".1 tak memuat isi lama: %q", lama)
	}
	if b.Size() != 0 {
		t.Fatalf("berkas utama tidak dipotong: %d byte", b.Size())
	}
}

func TestWritesAfterRotationStillLand(t *testing.T) {
	// Inti dari memilih O_APPEND: fd yang dipegang anak tetap sah sesudah
	// berkasnya dipotong. Tanpa O_APPEND, penulisan berikutnya jatuh di offset
	// lama dan berkasnya jadi lubang nol sepanjang isi yang sudah dibuang.
	b := testFile(t)
	fmt.Fprintln(b.File(), strings.Repeat("x", 500))
	if _, err := b.Rotate(2); err != nil {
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

func TestRetentionLimitEnforcedAndOldestDropped(t *testing.T) {
	b := testFile(t)
	for i := 1; i <= 5; i++ {
		fmt.Fprintf(b.File(), "putaran %d\n", i)
		if _, err := b.Rotate(2); err != nil {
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

func TestTailRecoversFromExternalTruncationViaSize(t *testing.T) {
	// Jaring kedua: pemotongan yang TIDAK lewat Rotate (mis. seseorang
	// menjalankan logrotate sendiri, atau berkasnya dikosongkan tangan) tetap
	// harus terdeteksi, walau tak ada yang memanggil Repeat().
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
		t.Fatalf("pemotongan dari luar tak terdeteksi: %v", got)
	}
}

func TestTailRecoversAfterFileTruncated(t *testing.T) {
	// Pembaca yang menyimpan position baca akan selamanya menunggu di position yang
	// lebih besar dari size berkas: log berhenti mengalir tanpa satu galat
	// pun, dan panelnya terlihat seperti unit yang berhenti bekerja.
	b := testFile(t)
	e := NewTail(b.Path(), true)

	fmt.Fprintln(b.File(), "sebelum")
	if got := e.Read(); len(got) != 1 || got[0] != "sebelum" {
		t.Fatalf("baca pertama = %v", got)
	}

	// Order yang sama dengan yang dipakai UnitLog: rotasi lalu Repeat().
	// Menebak rotasi dari size berkas TIDAK cukup — di sini isi barunya
	// kebetulan sepanjang isi lama, jadi ukurannya kembali persis ke position
	// baca dan berkasnya terlihat seperti tak pernah berubah.
	if _, err := b.Rotate(1); err != nil {
		t.Fatalf("rotasi: %v", err)
	}
	e.Repeat()
	fmt.Fprintln(b.File(), "sesudah")

	got := e.Read()
	if len(got) != 1 || got[0] != "sesudah" {
		t.Fatalf("ekor tak pulih sesudah pemotongan: %v", got)
	}
}

func TestTailHoldsBackIncompleteLine(t *testing.T) {
	b := testFile(t)
	e := NewTail(b.Path(), true)

	fmt.Fprint(b.File(), "seten")
	if got := e.Read(); len(got) != 0 {
		t.Fatalf("baris tanpa newline sudah dipancarkan: %v", got)
	}
	fmt.Fprint(b.File(), "gah\n")
	if got := e.Read(); len(got) != 1 || got[0] != "setengah" {
		t.Fatalf("baris tak disambung: %v", got)
	}
}

func TestRingReturnsNewestInOrder(t *testing.T) {
	c := NewRing(3)
	for i := 1; i <= 5; i++ {
		c.Add(Line{Teks: fmt.Sprint(i)})
	}
	got := c.Get(0)
	if len(got) != 3 {
		t.Fatalf("muat cincin tak ditegakkan: %d", len(got))
	}
	if got[0].Teks != "3" || got[2].Teks != "5" {
		t.Fatalf("urutan/isi salah: %v %v %v", got[0].Teks, got[1].Teks, got[2].Teks)
	}
}

func TestPartlyFilledRingReturnsNoEmptyLines(t *testing.T) {
	c := NewRing(10)
	c.Add(Line{Teks: "satu"})
	got := c.Get(5)
	if len(got) != 1 || got[0].Teks != "satu" {
		t.Fatalf("cincin setengah isi = %v", got)
	}
}

func TestLaggingViewerClosed_NotBlockingBroadcaster(t *testing.T) {
	s := NewBroadcast()
	ch, lepas := s.Subscribe()
	defer lepas()

	// Tak ada yang membaca ch. Penyiar TIDAK boleh menggantung.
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
		t.Fatal("penyiar memblokir pada viewer yang tak membaca — satu panel lambat menghentikan seluruh runner")
	}

	// Kanal yang tertinggal harus TERTUTUP, supaya pembacanya tahu ia diputus
	// alih-alih menunggu selamanya baris yang tak akan datang.
	for range ch {
	}
}

func TestBroadcastDoesNotPanicOnConcurrentViewerRelease(t *testing.T) {
	// Panik di goroutine tak bisa ditangkap pemanggilnya: satu "send on closed
	// channel" menjatuhkan SELURUH runner. Yang mencegahnya adalah pemeriksaan
	// tutup di dalam mutex yang sama dengan yang menutup kanalnya — dan itu
	// hanya bisa dibuktikan dengan menabrakkannya berulang.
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
