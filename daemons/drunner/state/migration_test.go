package state

import (
	"database/sql"
	"path/filepath"
	"testing"

	_ "modernc.org/sqlite"
)

// The old schema, exactly as installed on a machine that ran drunnerd before the column was
// renamed. Only the history table is needed — the migration under test touches nothing else,
// and copying the whole old schema here would be a second copy quietly drifting from the
// original.
const oldHistorySchema = `
CREATE TABLE IF NOT EXISTS riwayat (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    slug          TEXT NOT NULL,
    mulai_pada    INTEGER NOT NULL,
    selesai_pada  INTEGER,
    exit_code     INTEGER,
    sinyal        TEXT,
    sebab         TEXT
);`

// THE DEFECT CLASS GUARDED HERE DOES NOT SHOUT.
//
// `CREATE TABLE IF NOT EXISTS` does not touch an existing table, so a machine already
// running drunnerd keeps the old column name after the code renames it. What then fails is
// only the history close — on a path whose error is logged and then carried past — so the
// symptom is not an error but unit history that quietly stops filling, noticed only when
// someone goes looking for it.
func TestOldHistorySurvivesColumnRename(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "runner.sqlite")

	db, err := sql.Open("sqlite", "file:"+path)
	if err != nil {
		t.Fatalf("open old db: %v", err)
	}
	if _, err := db.Exec(oldHistorySchema); err != nil {
		t.Fatalf("install old schema: %v", err)
	}
	if _, err := db.Exec(
		`INSERT INTO riwayat (slug, mulai_pada, sinyal, sebab) VALUES (?, ?, ?, ?)`,
		"metrics", 1000, "SIGTERM", "dihentikan operator"); err != nil {
		t.Fatalf("fill old row: %v", err)
	}
	db.Close()

	store, err := Open(dir)
	if err != nil {
		t.Fatalf("Open on the old db failed — migration did not run: %v", err)
	}
	defer store.Close()

	// The old row has to remain readable through the new column name: RENAME COLUMN carries
	// its content across, and a mistaken migration that drops the column and adds a new one
	// would pass a name check while emptying the data.
	riwayat, err := store.LastHistory("metrics", 10)
	if err != nil {
		t.Fatalf("LastHistory sesudah migrasi: %v", err)
	}
	if len(riwayat) != 1 {
		t.Fatalf("want 1 history row carried over, got %d", len(riwayat))
	}
	if riwayat[0].Sinyal != "SIGTERM" {
		t.Errorf("signal of the old row = %q, want %q — content lost on rename", riwayat[0].Sinyal, "SIGTERM")
	}

	// And new writes have to land in that same column.
	id, err := store.StartHistory("metrics")
	if err != nil {
		t.Fatalf("StartHistory: %v", err)
	}
	if err := store.CloseHistory(id, 0, "SIGKILL", "uji"); err != nil {
		t.Fatalf("CloseHistory sesudah migrasi: %v", err)
	}
}

// A fresh database has no old column to rename, and a migration treating that as a failure
// would make every clean install refuse to start.
func TestMigrationDoesNotFailAFreshDatabase(t *testing.T) {
	store, err := Open(t.TempDir())
	if err != nil {
		t.Fatalf("Open new db: %v", err)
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
