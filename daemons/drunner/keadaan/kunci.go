package keadaan

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"fmt"
	"log"
	"os"
	"time"
)

var ErrTerkunci = errors.New("drunnerd lain sedang berjalan")

const (
	// Detak dan UmurBasi memakai pola yang sama dengan daemons/dmigrasi:
	// umur basi adalah KELIPATAN detak, bukan angka bulat yang kebetulan
	// terlihat rapi — supaya "berapa detak boleh terlewat" bisa dijawab.
	Detak    = 5 * time.Second
	UmurBasi = 3 * Detak
)

// Kunci memastikan hanya satu drunnerd yang mengawasi. Tanpanya, sebuah
// `drunnerd serve` yang diketik tangan di samping instans launchd akan
// menjalankan SALINAN KEDUA tiap unit: metricsd kedua gagal bind 3030 dan
// aichatd kedua merebut socket milik yang pertama.
type Kunci struct {
	store   *Store
	pemilik string
	batal   context.CancelFunc
}

func identitas() string {
	host, _ := os.Hostname()
	var n [8]byte
	// Bagian ketiga sengaja nonce acak, bukan boot id: membaca boot id butuh
	// asumsi platform yang berbeda antara macOS dan Linux, dan runner ini
	// harus bisa dipindah.
	_, _ = rand.Read(n[:])
	return fmt.Sprintf("%s:%d:%s", host, os.Getpid(), hex.EncodeToString(n[:]))
}

// Ambil merebut kunci, atau mengembalikan ErrTerkunci kalau pemiliknya masih
// berdetak. Pemanggil KELUAR saat itu terjadi — tidak menunggu, supaya proses
// tak menumpuk.
func Ambil(s *Store) (*Kunci, error) {
	aku := identitas()
	sekarang := time.Now().Unix()

	tx, err := s.db.Begin()
	if err != nil {
		return nil, err
	}
	defer tx.Rollback()

	var pemilik *string
	var detak int64
	if err := tx.QueryRow(`SELECT pemilik, detak_pada FROM kunci WHERE id = 1`).Scan(&pemilik, &detak); err != nil {
		return nil, fmt.Errorf("baca kunci: %w", err)
	}

	if pemilik != nil && *pemilik != "" {
		if sekarang-detak < int64(UmurBasi.Seconds()) {
			return nil, fmt.Errorf("%w: dipegang %s (detak %ds lalu)", ErrTerkunci, *pemilik, sekarang-detak)
		}
		// Pengambilalihan senyap membuat "kenapa unit ini restart" jadi
		// pertanyaan tanpa jejak.
		log.Printf("kunci basi milik %s diambil alih (detak terakhir %ds lalu)", *pemilik, sekarang-detak)
	}

	if _, err := tx.Exec(`UPDATE kunci SET pemilik = ?, detak_pada = ? WHERE id = 1`, aku, sekarang); err != nil {
		return nil, fmt.Errorf("ambil kunci: %w", err)
	}
	if err := tx.Commit(); err != nil {
		return nil, err
	}

	ctx, batal := context.WithCancel(context.Background())
	k := &Kunci{store: s, pemilik: aku, batal: batal}
	go k.berdetak(ctx)
	return k, nil
}

func (k *Kunci) berdetak(ctx context.Context) {
	t := time.NewTicker(Detak)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			// Berpagar pemilik: kalau kunci sudah direbut orang lain, kita
			// BERHENTI dan mengatakannya — memperpanjang kunci yang bukan
			// milik kita membuat dua runner sama-sama merasa berhak.
			res, err := k.store.db.Exec(
				`UPDATE kunci SET detak_pada = ? WHERE id = 1 AND pemilik = ?`,
				time.Now().Unix(), k.pemilik)
			if err != nil {
				log.Printf("PERINGATAN: detak kunci gagal: %v", err)
				continue
			}
			if n, _ := res.RowsAffected(); n == 0 {
				log.Printf("PERINGATAN: kunci sudah bukan milik kita lagi — berhenti berdetak")
				return
			}
		}
	}
}

func (k *Kunci) Lepas() {
	if k == nil {
		return
	}
	k.batal()
	// Pagar pemilik yang sama: pemilik lama tak boleh mengosongkan kunci
	// pemilik baru.
	_, _ = k.store.db.Exec(`UPDATE kunci SET pemilik = NULL WHERE id = 1 AND pemilik = ?`, k.pemilik)
}
