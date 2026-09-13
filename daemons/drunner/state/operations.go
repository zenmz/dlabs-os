package state

import (
	"database/sql"
	"errors"
	"time"
)

// --- the managed list ---
//
// THREE states, not two, and the difference matters. A row that is ABSENT means nobody has
// ever decided anything about this unit — and that is not the same thing as "it has been
// decided not to run". The first is decided by the runner itself (run it, unless a launchd
// plist still holds it); the second is the operator's will expressed through `kembalikan`,
// and it has to survive until revoked.
//
// Conflate the two and `kembalikan` only lasts until the next reload: a unit just released
// gets started again by the runner at precisely the second its replacement plist has not
// yet been written.

func (s *Store) Managed(slug string) (bool, error) {
	kelola, _, err := s.ManagedRecorded(slug)
	return kelola, err
}

// ManagedRecorded returns the value AND whether it was ever recorded.
func (s *Store) ManagedRecorded(slug string) (kelola, tercatat bool, err error) {
	var n int
	var diputuskan int
	err = s.db.QueryRow(`SELECT dikelola, kelola_diputuskan FROM unit_state WHERE slug = ?`, slug).
		Scan(&n, &diputuskan)
	if errors.Is(err, sql.ErrNoRows) {
		return false, false, nil
	}
	// tercatat means SOMEONE HAS AN OPINION about who owns this unit — not merely "a row
	// exists". A row can be born from `stop`, which expresses no such opinion.
	return n == 1, diputuskan == 1, err
}

func (s *Store) SetManaged(slug string, kelola bool) error {
	n := 0
	if kelola {
		n = 1
	}
	_, err := s.db.Exec(`
        INSERT INTO unit_state (slug, dikelola, kelola_diputuskan, diubah_pada) VALUES (?, ?, 1, ?)
        ON CONFLICT (slug) DO UPDATE SET
            dikelola = excluded.dikelola,
            kelola_diputuskan = 1,
            diubah_pada = excluded.diubah_pada`,
		slug, n, time.Now().Unix())
	return err
}

// Disabled is a MANUAL deactivation through `drunnerd stop`, separate from `enabled: false`
// in the manifest. Two different axes: one is the operator's decision today, the other is
// the package's declaration. Merge them and `reload` brings back a unit someone has just
// deliberately shut down.
// SetDisabled writes kelola_diputuskan = 0 explicitly, and leaves it alone when the row
// already exists: stopping a unit is not a statement that the runner no longer has authority
// over it. Relying on the column DEFAULT here works today and is quietly wrong the moment
// that default changes.
func (s *Store) SetDisabled(slug string, mati bool) error {
	n := 0
	if mati {
		n = 1
	}
	_, err := s.db.Exec(`
        INSERT INTO unit_state (slug, dimatikan, kelola_diputuskan, diubah_pada) VALUES (?, ?, 0, ?)
        ON CONFLICT (slug) DO UPDATE SET dimatikan = excluded.dimatikan, diubah_pada = excluded.diubah_pada`,
		slug, n, time.Now().Unix())
	return err
}

func (s *Store) Disabled(slug string) (bool, error) {
	var n int
	err := s.db.QueryRow(`SELECT dimatikan FROM unit_state WHERE slug = ?`, slug).Scan(&n)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	return n == 1, err
}

// --- process records, for adoption ---

type Process struct {
	Slug      string
	PID       int
	MulaiPada string // `ps -o lstart=` output verbatim
	ArgvSidik string
}

func (s *Store) RecordProcess(p Process) error {
	_, err := s.db.Exec(`
        INSERT INTO proses (slug, pid, mulai_pada, argv_sidik, dicatat_pada) VALUES (?, ?, ?, ?, ?)
        ON CONFLICT (slug) DO UPDATE SET
            pid = excluded.pid, mulai_pada = excluded.mulai_pada,
            argv_sidik = excluded.argv_sidik, dicatat_pada = excluded.dicatat_pada`,
		p.Slug, p.PID, p.MulaiPada, p.ArgvSidik, time.Now().Unix())
	return err
}

func (s *Store) ForgetProcess(slug string) error {
	_, err := s.db.Exec(`DELETE FROM proses WHERE slug = ?`, slug)
	return err
}

func (s *Store) AllProcesses() ([]Process, error) {
	rows, err := s.db.Query(`SELECT slug, pid, mulai_pada, argv_sidik FROM proses`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Process
	for rows.Next() {
		var p Process
		if err := rows.Scan(&p.Slug, &p.PID, &p.MulaiPada, &p.ArgvSidik); err != nil {
			return nil, err
		}
		out = append(out, p)
	}
	return out, rows.Err()
}

// --- history ---

type History struct {
	Slug      string
	MulaiPada time.Time
	Selesai   *time.Time
	ExitCode  *int
	Sinyal    string
	Sebab     string
}

func (s *Store) StartHistory(slug string) (int64, error) {
	res, err := s.db.Exec(`INSERT INTO riwayat (slug, mulai_pada) VALUES (?, ?)`, slug, time.Now().Unix())
	if err != nil {
		return 0, err
	}
	return res.LastInsertId()
}

func (s *Store) CloseHistory(id int64, exitCode int, sig, sebab string) error {
	_, err := s.db.Exec(
		`UPDATE riwayat SET selesai_pada = ?, exit_code = ?, signal = ?, sebab = ? WHERE id = ?`,
		time.Now().Unix(), exitCode, sig, sebab, id)
	return err
}

// RestartsSince counts how many times a unit started since a given time. Used for
// crash-loop detection, and deliberately read from PERSISTENT history: an in-memory counter
// restarts from zero on every runner restart, so a permanently broken unit would never be
// declared a crash-loop for as long as its runner was restless too.
func (s *Store) RestartsSince(slug string, sejak time.Time) (int, error) {
	var n int
	err := s.db.QueryRow(`SELECT COUNT(*) FROM riwayat WHERE slug = ? AND mulai_pada >= ?`,
		slug, sejak.Unix()).Scan(&n)
	return n, err
}

func (s *Store) LastHistory(slug string, batas int) ([]History, error) {
	rows, err := s.db.Query(`
        SELECT slug, mulai_pada, selesai_pada, exit_code, signal, sebab
        FROM riwayat WHERE slug = ? ORDER BY id DESC LIMIT ?`, slug, batas)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var out []History
	for rows.Next() {
		var (
			r       History
			mulai   int64
			selesai sql.NullInt64
			kode    sql.NullInt64
			sig     sql.NullString
			sebab   sql.NullString
		)
		if err := rows.Scan(&r.Slug, &mulai, &selesai, &kode, &sig, &sebab); err != nil {
			return nil, err
		}
		r.MulaiPada = time.Unix(mulai, 0)
		if selesai.Valid {
			t := time.Unix(selesai.Int64, 0)
			r.Selesai = &t
		}
		if kode.Valid {
			k := int(kode.Int64)
			r.ExitCode = &k
		}
		r.Sinyal, r.Sebab = sig.String, sebab.String
		out = append(out, r)
	}
	return out, rows.Err()
}

// PruneHistory keeps the history table from growing forever. The number discarded is
// RETURNED so the caller can record it — a silent prune reads as "there was never anything
// there".
func (s *Store) PruneHistory(simpanPerUnit int) (int64, error) {
	res, err := s.db.Exec(`
        DELETE FROM riwayat WHERE id NOT IN (
            SELECT id FROM riwayat r2 WHERE r2.slug = riwayat.slug ORDER BY id DESC LIMIT ?
        )`, simpanPerUnit)
	if err != nil {
		return 0, err
	}
	return res.RowsAffected()
}
