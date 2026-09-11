package main

import (
	"context"
	"database/sql"
	"time"

	_ "modernc.org/sqlite"
)

// Store membungkus SQLite (WAL) sebagai satu-satunya writer metrik.
type Store struct {
	db        *sql.DB
	retention time.Duration
}

func NewStore(path string, retention time.Duration) (*Store, error) {
	// WAL + busy_timeout supaya pembaca (Laravel) tidak bentrok dengan writer.
	dsn := path + "?_pragma=journal_mode(WAL)&_pragma=busy_timeout(5000)&_pragma=synchronous(NORMAL)"
	db, err := sql.Open("sqlite", dsn)
	if err != nil {
		return nil, err
	}
	// Satu writer saja — batasi koneksi agar konsisten.
	db.SetMaxOpenConns(1)

	if _, err := db.Exec(`CREATE TABLE IF NOT EXISTS samples (
		ts         INTEGER PRIMARY KEY,
		cpu_pct    REAL,
		ram_used   INTEGER,
		ram_total  INTEGER,
		ram_pct    REAL,
		disk_used  INTEGER,
		disk_total INTEGER,
		disk_pct   REAL
	)`); err != nil {
		db.Close()
		return nil, err
	}

	return &Store{db: db, retention: retention}, nil
}

func (s *Store) Insert(sm Sample) error {
	_, err := s.db.Exec(
		`INSERT OR REPLACE INTO samples
		 (ts, cpu_pct, ram_used, ram_total, ram_pct, disk_used, disk_total, disk_pct)
		 VALUES (?, ?, ?, ?, ?, ?, ?, ?)`,
		sm.TS, sm.CPU, sm.RAM.Used, sm.RAM.Total, sm.RAM.Pct,
		sm.Disk.Used, sm.Disk.Total, sm.Disk.Pct,
	)
	return err
}

// Query mengembalikan sampel ter-downsample untuk rentang terakhir rangeDur,
// di-bucket per step memakai AVG (agar range panjang tetap ringan).
func (s *Store) Query(rangeDur, step time.Duration) ([]Sample, error) {
	from := time.Now().Add(-rangeDur).Unix()
	stepSec := int64(step.Seconds())
	if stepSec < 1 {
		stepSec = 1
	}

	rows, err := s.db.Query(`
		SELECT
			(ts/?)*?            AS bucket,
			AVG(cpu_pct),
			AVG(ram_used), AVG(ram_total), AVG(ram_pct),
			AVG(disk_used), AVG(disk_total), AVG(disk_pct)
		FROM samples
		WHERE ts >= ?
		GROUP BY bucket
		ORDER BY bucket`, stepSec, stepSec, from)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	out := make([]Sample, 0)
	for rows.Next() {
		var sm Sample
		var ramUsed, ramTotal, diskUsed, diskTotal float64
		if err := rows.Scan(
			&sm.TS, &sm.CPU,
			&ramUsed, &ramTotal, &sm.RAM.Pct,
			&diskUsed, &diskTotal, &sm.Disk.Pct,
		); err != nil {
			return nil, err
		}
		sm.RAM.Used = uint64(ramUsed)
		sm.RAM.Total = uint64(ramTotal)
		sm.Disk.Used = uint64(diskUsed)
		sm.Disk.Total = uint64(diskTotal)
		out = append(out, sm)
	}
	return out, rows.Err()
}

// RunRetention menghapus sampel lebih tua dari retention secara periodik.
func (s *Store) RunRetention(ctx context.Context, every time.Duration) {
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			cutoff := time.Now().Add(-s.retention).Unix()
			_, _ = s.db.Exec(`DELETE FROM samples WHERE ts < ?`, cutoff)
			_, _ = s.db.Exec(`PRAGMA wal_checkpoint(TRUNCATE)`)
		}
	}
}

func (s *Store) Close() error { return s.db.Close() }
