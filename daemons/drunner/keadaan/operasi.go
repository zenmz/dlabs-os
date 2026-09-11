package keadaan

import (
	"database/sql"
	"errors"
	"time"
)

// --- daftar kelola ---
//
// TIGA keadaan, bukan dua, dan bedanya penting. Baris yang TAK ADA berarti
// belum ada yang pernah memutuskan apa pun tentang unit ini — dan itu bukan
// hal yang sama dengan "sudah diputuskan untuk tidak dijalankan". Yang pertama
// diputuskan runner sendiri (jalan, kecuali masih ada plist launchd yang
// memegangnya); yang kedua adalah kehendak operator lewat `kembalikan`, dan ia
// harus bertahan sampai dicabut.
//
// Kalau keduanya disamakan, `kembalikan` cuma bertahan sampai reload
// berikutnya: unit yang baru saja dilepas akan dijalankan lagi oleh runner
// justru pada detik ketika plist penggantinya belum sempat ditulis.

func (s *Store) Dikelola(slug string) (bool, error) {
	kelola, _, err := s.KelolaTercatat(slug)
	return kelola, err
}

// KelolaTercatat mengembalikan nilainya DAN apakah ia pernah dicatat.
func (s *Store) KelolaTercatat(slug string) (kelola, tercatat bool, err error) {
	var n int
	var diputuskan int
	err = s.db.QueryRow(`SELECT dikelola, kelola_diputuskan FROM unit_state WHERE slug = ?`, slug).
		Scan(&n, &diputuskan)
	if errors.Is(err, sql.ErrNoRows) {
		return false, false, nil
	}
	// tercatat berarti ADA YANG BERPENDAPAT soal kepemilikan unit ini — bukan
	// sekadar "barisnya ada". Baris bisa lahir dari `stop`, yang tak berpendapat.
	return n == 1, diputuskan == 1, err
}

func (s *Store) SetDikelola(slug string, kelola bool) error {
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

// Dimatikan adalah penonaktifan MANUAL lewat `drunnerd stop`, terpisah dari
// `enabled: false` di manifest. Dua sumbu berbeda: yang satu keputusan operator
// hari ini, yang satu deklarasi paket. Menyatukannya berarti `reload` menghidupkan
// kembali unit yang baru saja sengaja dimatikan orang.
// SetDimatikan menulis kelola_diputuskan = 0 secara eksplisit, dan tak
// menyentuhnya saat barisnya sudah ada: menghentikan sebuah unit bukan
// pernyataan bahwa runner tak lagi berwenang atasnya. Mengandalkan DEFAULT
// kolom di sini bekerja hari ini dan diam-diam salah begitu defaultnya berubah.
func (s *Store) SetDimatikan(slug string, mati bool) error {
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

func (s *Store) Dimatikan(slug string) (bool, error) {
	var n int
	err := s.db.QueryRow(`SELECT dimatikan FROM unit_state WHERE slug = ?`, slug).Scan(&n)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	return n == 1, err
}

// --- catatan proses, untuk adopsi ---

type Proses struct {
	Slug      string
	PID       int
	MulaiPada string // keluaran `ps -o lstart=` apa adanya
	ArgvSidik string
}

func (s *Store) CatatProses(p Proses) error {
	_, err := s.db.Exec(`
        INSERT INTO proses (slug, pid, mulai_pada, argv_sidik, dicatat_pada) VALUES (?, ?, ?, ?, ?)
        ON CONFLICT (slug) DO UPDATE SET
            pid = excluded.pid, mulai_pada = excluded.mulai_pada,
            argv_sidik = excluded.argv_sidik, dicatat_pada = excluded.dicatat_pada`,
		p.Slug, p.PID, p.MulaiPada, p.ArgvSidik, time.Now().Unix())
	return err
}

func (s *Store) LupakanProses(slug string) error {
	_, err := s.db.Exec(`DELETE FROM proses WHERE slug = ?`, slug)
	return err
}

func (s *Store) SemuaProses() ([]Proses, error) {
	rows, err := s.db.Query(`SELECT slug, pid, mulai_pada, argv_sidik FROM proses`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Proses
	for rows.Next() {
		var p Proses
		if err := rows.Scan(&p.Slug, &p.PID, &p.MulaiPada, &p.ArgvSidik); err != nil {
			return nil, err
		}
		out = append(out, p)
	}
	return out, rows.Err()
}

// --- riwayat ---

type Riwayat struct {
	Slug      string
	MulaiPada time.Time
	Selesai   *time.Time
	ExitCode  *int
	Sinyal    string
	Sebab     string
}

func (s *Store) MulaiRiwayat(slug string) (int64, error) {
	res, err := s.db.Exec(`INSERT INTO riwayat (slug, mulai_pada) VALUES (?, ?)`, slug, time.Now().Unix())
	if err != nil {
		return 0, err
	}
	return res.LastInsertId()
}

func (s *Store) TutupRiwayat(id int64, exitCode int, sinyal, sebab string) error {
	_, err := s.db.Exec(
		`UPDATE riwayat SET selesai_pada = ?, exit_code = ?, sinyal = ?, sebab = ? WHERE id = ?`,
		time.Now().Unix(), exitCode, sinyal, sebab, id)
	return err
}

// RestartSejak menghitung berapa kali unit dimulai sejak waktu tertentu.
// Dipakai deteksi crash-loop, dan sengaja dibaca dari riwayat yang PERSISTEN:
// penghitung di memori mengulang dari nol tiap runner restart, sehingga unit
// yang rusak permanen tak pernah dinyatakan crash-loop selama runner-nya juga
// ikut gelisah.
func (s *Store) RestartSejak(slug string, sejak time.Time) (int, error) {
	var n int
	err := s.db.QueryRow(`SELECT COUNT(*) FROM riwayat WHERE slug = ? AND mulai_pada >= ?`,
		slug, sejak.Unix()).Scan(&n)
	return n, err
}

func (s *Store) RiwayatTerakhir(slug string, batas int) ([]Riwayat, error) {
	rows, err := s.db.Query(`
        SELECT slug, mulai_pada, selesai_pada, exit_code, sinyal, sebab
        FROM riwayat WHERE slug = ? ORDER BY id DESC LIMIT ?`, slug, batas)
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var out []Riwayat
	for rows.Next() {
		var (
			r       Riwayat
			mulai   int64
			selesai sql.NullInt64
			kode    sql.NullInt64
			sinyal  sql.NullString
			sebab   sql.NullString
		)
		if err := rows.Scan(&r.Slug, &mulai, &selesai, &kode, &sinyal, &sebab); err != nil {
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
		r.Sinyal, r.Sebab = sinyal.String, sebab.String
		out = append(out, r)
	}
	return out, rows.Err()
}

// PangkasRiwayat menahan tabel riwayat supaya tak tumbuh selamanya. Jumlah yang
// dibuang DIKEMBALIKAN supaya pemanggil bisa mencatatnya — pemangkasan senyap
// terbaca sebagai "tak pernah ada apa-apa di sana".
func (s *Store) PangkasRiwayat(simpanPerUnit int) (int64, error) {
	res, err := s.db.Exec(`
        DELETE FROM riwayat WHERE id NOT IN (
            SELECT id FROM riwayat r2 WHERE r2.slug = riwayat.slug ORDER BY id DESC LIMIT ?
        )`, simpanPerUnit)
	if err != nil {
		return 0, err
	}
	return res.RowsAffected()
}
