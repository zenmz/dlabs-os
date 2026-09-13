//go:build unix

package awasi

import (
	"syscall"
	"testing"
)

func bacaBatas(t *testing.T) syscall.Rlimit {
	t.Helper()
	var r syscall.Rlimit
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		t.Fatalf("getrlimit: %v", err)
	}
	return r
}

// Batas lunak yang rendah BENAR-BENAR naik.
//
// Nilai awalnya diturunkan dulu ke 256 — persis yang diberi launchd — supaya uji
// ini tak bisa lulus di mesin yang batasnya kebetulan sudah tinggi. Tanpa
// penurunan itu, `NaikkanBatasBerkas` mengambil cabang "sudah cukup" dan tak satu
// pun barisnya yang penting dijalankan.
func TestNaikkanBatasBerkasMenaikkanYangRendah(t *testing.T) {
	asli := bacaBatas(t)
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	rendah := asli
	rendah.Cur = 256
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &rendah); err != nil {
		t.Skipf("tak bisa menurunkan batas untuk menyiapkan uji: %v", err)
	}

	lama, baru, err := NaikkanBatasBerkas()
	if err != nil {
		t.Fatalf("NaikkanBatasBerkas: %v", err)
	}
	if lama != 256 {
		t.Fatalf("batas lama dilaporkan %d, seharusnya 256", lama)
	}

	diharap := BatasBerkasDiinginkan
	if asli.Max < diharap {
		diharap = asli.Max
	}
	if baru != diharap {
		t.Fatalf("batas baru %d, seharusnya %d", baru, diharap)
	}

	// Yang dikembalikan harus angka yang BERLAKU, bukan angka yang diminta.
	if berlaku := bacaBatas(t); berlaku.Cur != baru {
		t.Fatalf("dilaporkan %d tapi yang berlaku %d", baru, berlaku.Cur)
	}
}

// Kontrol pembanding: batas yang sudah cukup tinggi TIDAK diturunkan.
//
// Tanpa uji ini, implementasi yang selalu menulis `BatasBerkasDiinginkan` juga
// lulus uji di atas — dan di mesin yang batasnya sengaja disetel lebih tinggi, ia
// diam-diam memangkasnya.
func TestNaikkanBatasBerkasTakMenurunkanYangSudahTinggi(t *testing.T) {
	asli := bacaBatas(t)
	if asli.Max <= BatasBerkasDiinginkan {
		t.Skip("batas keras tak menyisakan ruang di atas nilai yang diinginkan")
	}
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	tinggi := asli
	tinggi.Cur = BatasBerkasDiinginkan + 1024
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &tinggi); err != nil {
		t.Skipf("tak bisa menaikkan batas untuk menyiapkan uji: %v", err)
	}

	lama, baru, err := NaikkanBatasBerkas()
	if err != nil {
		t.Fatalf("NaikkanBatasBerkas: %v", err)
	}
	if lama != tinggi.Cur || baru != tinggi.Cur {
		t.Fatalf("batas %d diubah jadi %d — yang sudah cukup tak boleh disentuh", lama, baru)
	}
}

// Permintaan tak pernah melampaui batas KERAS.
//
// Setrlimit menolak seluruh panggilan kalau Cur melebihi Max, jadi implementasi
// yang tak menjepit ke Max gagal menaikkan apa pun di mesin berbatas keras rendah
// — dan gagalnya berbentuk galat, bukan batas yang naik sebagian.
func TestNaikkanBatasBerkasMenjepitKeBatasKeras(t *testing.T) {
	asli := bacaBatas(t)
	t.Cleanup(func() { _ = syscall.Setrlimit(syscall.RLIMIT_NOFILE, &asli) })

	sempit := asli
	sempit.Cur = 256
	sempit.Max = 512
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &sempit); err != nil {
		t.Skipf("tak bisa mempersempit batas keras: %v", err)
	}

	lama, baru, err := NaikkanBatasBerkas()
	if err != nil {
		t.Fatalf("NaikkanBatasBerkas: %v", err)
	}
	if lama != 256 || baru != 512 {
		t.Fatalf("dari %d ke %d, seharusnya 256 ke 512 (batas keras)", lama, baru)
	}
}
