// Package keadaan menyimpan hal-hal yang harus selamat dari matinya runner:
// proses mana milik unit mana (supaya bisa diadopsi kembali), unit mana yang
// sudah diambil alih dari launchd, dan riwayat restart.
//
// BATAS YANG DINYATAKAN: state di sini boleh dibuang. Yang hilang bersamanya
// adalah kemampuan mengadopsi proses yang sedang running — bukan kebenaran
// konfigurasi, yang selalu dihitung ulang dari manifest.
package state

import (
	"database/sql"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	_ "modernc.org/sqlite"
)

type Store struct {
	db   *sql.DB
	path string
}

// schema. Tanpa backtick di dalamnya — ini raw string Go, dan satu backtick
// akan mengakhirinya lebih awal dengan galat sintaks yang jauh dari sebabnya.
const schema = `
CREATE TABLE IF NOT EXISTS kunci (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    pemilik       TEXT,
    detak_pada    INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS unit_state (
    slug          TEXT PRIMARY KEY,
    dikelola      INTEGER NOT NULL DEFAULT 0,
    -- Kepemilikan punya TIGA keadaan, dan dikelola sendirian hanya bisa
    -- menyatakan dua. Line unit_state juga ditulis saat unit dihentikan, dan
    -- penghentian tak berpendapat apa pun soal kepemilikan; tanpa kolom ini,
    -- baris yang lahir dari penghentian tak bisa dibedakan dari unit yang
    -- sengaja dilepas operator.
    kelola_diputuskan INTEGER NOT NULL DEFAULT 0,
    dimatikan     INTEGER NOT NULL DEFAULT 0,
    sidik         TEXT NOT NULL DEFAULT '',
    diubah_pada   INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS proses (
    slug          TEXT PRIMARY KEY,
    pid           INTEGER NOT NULL,
    mulai_pada    TEXT NOT NULL,
    argv_sidik    TEXT NOT NULL,
    dicatat_pada  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS riwayat (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    slug          TEXT NOT NULL,
    mulai_pada    INTEGER NOT NULL,
    selesai_pada  INTEGER,
    exit_code     INTEGER,
    signal        TEXT,
    sebab         TEXT
);

CREATE INDEX IF NOT EXISTS idx_riwayat_slug ON riwayat (slug, id DESC);
`

func Open(runtimeDir string) (*Store, error) {
	if err := os.MkdirAll(runtimeDir, 0o700); err != nil {
		return nil, fmt.Errorf("siapkan runtime dir: %w", err)
	}
	path := filepath.Join(runtimeDir, "runner.sqlite")

	dsn := fmt.Sprintf("file:%s?_pragma=journal_mode(WAL)&_pragma=synchronous(FULL)"+
		"&_pragma=busy_timeout(5000)&_pragma=foreign_keys(1)", path)
	db, err := sql.Open("sqlite", dsn)
	if err != nil {
		return nil, fmt.Errorf("buka state: %w", err)
	}
	// SQLite hanya punya satu penulis; pool yang lebih besar cuma mengubah
	// serialisasi jadi SQLITE_BUSY.
	db.SetMaxOpenConns(1)

	if _, err := db.Exec(schema); err != nil {
		db.Close()
		return nil, fmt.Errorf("schema state: %w", err)
	}
	if err := migrate(db); err != nil {
		db.Close()
		return nil, err
	}
	if _, err := db.Exec(`INSERT INTO kunci (id) VALUES (1) ON CONFLICT (id) DO NOTHING`); err != nil {
		db.Close()
		return nil, fmt.Errorf("siapkan baris kunci: %w", err)
	}

	for _, p := range []string{path, path + "-wal", path + "-shm"} {
		_ = os.Chmod(p, 0o600)
	}
	return &Store{db: db, path: path}, nil
}

// migrate = daftar ALTER yang galat "duplicate column" nya ditelan. Bukan tabel
// versi: state ini kecil dan boleh dibuang, jadi mesin migrate penuh cuma
// menambah hal yang bisa salah.
func migrate(db *sql.DB) error {
	tambahan := []string{
		// DEFAULT 1 di sini, DEFAULT 0 di schema, dan bedanya disengaja.
		//
		// Skema menjawab "baris baru: apakah kepemilikannya sudah diputuskan?"
		// — belum. ALTER menjawab pertanyaan lain: "baris yang sudah ada
		// sebelum kolom ini lahir." Di sana nilai dikelola-nya SUDAH menjadi
		// keputusan yang berlaku, dan membacanya sebagai 'belum diputuskan'
		// akan menyalakan sendiri unit yang sengaja dilepas operator.
		`ALTER TABLE unit_state ADD COLUMN kelola_diputuskan INTEGER NOT NULL DEFAULT 1`,
	}
	for _, q := range tambahan {
		if _, err := db.Exec(q); err != nil && !dupColumn(err) {
			return fmt.Errorf("migrate state: %s: %w", q, err)
		}
	}

	// Penggantian nama kolom, bukan penambahan: `CREATE TABLE IF NOT EXISTS` tak menyentuh
	// tabel yang sudah ada, jadi mesin yang sudah punya runner.sqlite tetap memakai nama
	// lama sampai ALTER ini jalan. Tanpa itu setiap penutupan riwayat gagal dengan "no such
	// column" — di jalur yang galatnya cuma dicatat, jadi yang terlihat hanyalah riwayat
	// yang diam-diam berhenti terisi.
	//
	// Dua galat yang ditelan menjawab dua keadaan sah: basis data baru sudah memakai nama
	// barunya, dan basis data yang sudah pernah dimigrasi tak punya kolom lamanya lagi.
	for _, q := range []string{
		`ALTER TABLE riwayat RENAME COLUMN sinyal TO signal`,
	} {
		if _, err := db.Exec(q); err != nil && !noSuchColumn(err) && !dupColumn(err) {
			return fmt.Errorf("migrate state: %s: %w", q, err)
		}
	}

	return nil
}

func dupColumn(err error) bool {
	return err != nil && strings.Contains(err.Error(), "duplicate column name")
}

func noSuchColumn(err error) bool {
	return err != nil && strings.Contains(err.Error(), "no such column")
}

func (s *Store) Close() error { return s.db.Close() }
func (s *Store) Path() string { return s.path }
