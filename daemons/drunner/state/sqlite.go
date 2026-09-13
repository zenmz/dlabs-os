// Package state stores what has to survive the runner dying: which process belongs to which
// unit (so it can be adopted back), which units have been taken over from launchd, and the
// restart history.
//
// STATED LIMIT: the state here may be thrown away. What goes with it is the ability to adopt
// running processes — not the correctness of the configuration, which is always recomputed
// from the manifests.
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

// schema. No backtick inside it — this is a Go raw string, and one backtick would end it
// early with a syntax error far from its cause.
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
	// SQLite has a single writer; a larger pool merely turns serialisation into
	// SQLITE_BUSY.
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

// migrate = a list of ALTERs whose "duplicate column" errors are swallowed. Not a version
// table: this state is small and disposable, so a full migration engine would only add more
// that can go wrong.
func migrate(db *sql.DB) error {
	tambahan := []string{
		// DEFAULT 1 here, DEFAULT 0 in the schema, and the difference is deliberate.
		//
		// The schema answers "a new row: has its ownership been decided?" — not yet. The
		// ALTER answers a different question: "rows that existed before this column was
		// born." For those, the managed value has ALREADY become a decision in force, and
		// reading it as 'not yet decided' would start up a unit the operator deliberately
		// released.
		`ALTER TABLE unit_state ADD COLUMN kelola_diputuskan INTEGER NOT NULL DEFAULT 1`,
	}
	for _, q := range tambahan {
		if _, err := db.Exec(q); err != nil && !dupColumn(err) {
			return fmt.Errorf("migrate state: %s: %w", q, err)
		}
	}

	// A column rename, not an addition: `CREATE TABLE IF NOT EXISTS` does not touch a table
	// that already exists, so a machine that already has runner.sqlite keeps the old name
	// until this ALTER runs. Without it every history close fails with "no such column" — on
	// a path whose error is merely logged, so all anyone sees is history that quietly stops
	// filling.
	//
	// The two swallowed errors answer two legitimate states: a new database already uses the
	// new name, and an already-migrated one no longer has the old column.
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
