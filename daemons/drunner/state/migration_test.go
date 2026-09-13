package state

import (
	"database/sql"
	"path/filepath"
	"testing"

	_ "modernc.org/sqlite"
)

// Skema lama, persis seperti yang sudah terpasang di mesin yang memakai drunnerd sebelum
// kolomnya berganti nama. Hanya tabel riwayat yang perlu — migrasi yang diuji cuma
// menyentuh itu, dan menyalin seluruh skema lama ke sini akan jadi salinan kedua yang
// menyimpang diam-diam dari yang asli.
const skemaRiwayatLama = `
CREATE TABLE IF NOT EXISTS riwayat (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    slug          TEXT NOT NULL,
    mulai_pada    INTEGER NOT NULL,
    selesai_pada  INTEGER,
    exit_code     INTEGER,
    sinyal        TEXT,
    sebab         TEXT
);`

// KELAS CACAT YANG DIJAGA DI SINI TIDAK BERTERIAK.
//
// `CREATE TABLE IF NOT EXISTS` tak menyentuh tabel yang sudah ada, jadi mesin yang sudah
// menjalankan drunnerd tetap memakai nama kolom lama sesudah kodenya berganti nama. Yang
// gagal lalu hanya penutupan riwayat — di jalur yang galatnya dicatat lalu dilanjutkan —
// sehingga gejalanya bukan galat melainkan riwayat unit yang diam-diam berhenti terisi,
// dan itu baru disadari saat seseorang mencarinya.
func TestRiwayatLamaTerbawaSesudahKolomBergantiNama(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "runner.sqlite")

	db, err := sql.Open("sqlite", "file:"+path)
	if err != nil {
		t.Fatalf("buka db lama: %v", err)
	}
	if _, err := db.Exec(skemaRiwayatLama); err != nil {
		t.Fatalf("pasang skema lama: %v", err)
	}
	if _, err := db.Exec(
		`INSERT INTO riwayat (slug, mulai_pada, sinyal, sebab) VALUES (?, ?, ?, ?)`,
		"metrics", 1000, "SIGTERM", "dihentikan operator"); err != nil {
		t.Fatalf("isi baris lama: %v", err)
	}
	db.Close()

	store, err := Open(dir)
	if err != nil {
		t.Fatalf("Open atas db lama gagal — migrasi tak jalan: %v", err)
	}
	defer store.Close()

	// Baris lama harus tetap terbaca lewat nama kolom yang baru: RENAME COLUMN memindahkan
	// isinya, dan migrasi yang keliru membuang kolom lalu menambah yang baru akan lulus
	// pemeriksaan nama sambil mengosongkan datanya.
	riwayat, err := store.LastHistory("metrics", 10)
	if err != nil {
		t.Fatalf("LastHistory sesudah migrasi: %v", err)
	}
	if len(riwayat) != 1 {
		t.Fatalf("mau 1 baris riwayat yang terbawa, dapat %d", len(riwayat))
	}
	if riwayat[0].Sinyal != "SIGTERM" {
		t.Errorf("sinyal baris lama = %q, mau %q — isinya hilang saat rename", riwayat[0].Sinyal, "SIGTERM")
	}

	// Dan penulisan baru harus mendarat di kolom yang sama.
	id, err := store.StartHistory("metrics")
	if err != nil {
		t.Fatalf("StartHistory: %v", err)
	}
	if err := store.CloseHistory(id, 0, "SIGKILL", "uji"); err != nil {
		t.Fatalf("CloseHistory sesudah migrasi: %v", err)
	}
}

// Basis data baru tak punya kolom lama untuk diganti namanya, dan migrasi yang menganggap
// itu kegagalan akan membuat setiap instalasi bersih menolak menyala.
func TestMigrasiTakMenggagalkanBasisDataBaru(t *testing.T) {
	store, err := Open(t.TempDir())
	if err != nil {
		t.Fatalf("Open db baru: %v", err)
	}
	defer store.Close()

	id, err := store.StartHistory("p2p")
	if err != nil {
		t.Fatalf("StartHistory: %v", err)
	}
	if err := store.CloseHistory(id, 1, "SIGTERM", "uji"); err != nil {
		t.Fatalf("CloseHistory: %v", err)
	}
}
