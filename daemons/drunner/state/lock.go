package state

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

var ErrLocked = errors.New("drunnerd lain sedang berjalan")

const (
	// Detak and UmurBasi follow the same pattern as daemons/dmigrasi: the stale age is a
	// MULTIPLE of the heartbeat, not a round number that merely looks tidy — so that "how
	// many beats may be missed" has an answer.
	Detak    = 5 * time.Second
	UmurBasi = 3 * Detak
)

// Lock ensures only one drunnerd supervises. Without it a hand-typed `drunnerd serve`
// alongside the launchd instance would start a SECOND COPY of every unit: the second
// metricsd fails to bind 3030 and the second aichatd steals the first one's socket.
type Lock struct {
	store   *Store
	pemilik string
	batal   context.CancelFunc
}

func identity() string {
	host, _ := os.Hostname()
	var n [8]byte
	// The third part is deliberately a random nonce rather than a boot id: reading a boot
	// id needs platform assumptions that differ between macOS and Linux, and this runner has
	// to stay portable.
	_, _ = rand.Read(n[:])
	return fmt.Sprintf("%s:%d:%s", host, os.Getpid(), hex.EncodeToString(n[:]))
}

// Get seizes the lock, or returns ErrLocked while its owner is still beating. The caller
// EXITS when that happens — it does not wait, so processes do not pile up.
func Get(s *Store) (*Lock, error) {
	aku := identity()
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
			return nil, fmt.Errorf("%w: dipegang %s (detak %ds lalu)", ErrLocked, *pemilik, sekarang-detak)
		}
		// A silent take-over turns "why did this unit restart" into a question with no
		// trail to follow.
		log.Printf("kunci basi milik %s diambil alih (detak terakhir %ds lalu)", *pemilik, sekarang-detak)
	}

	if _, err := tx.Exec(`UPDATE kunci SET pemilik = ?, detak_pada = ? WHERE id = 1`, aku, sekarang); err != nil {
		return nil, fmt.Errorf("ambil kunci: %w", err)
	}
	if err := tx.Commit(); err != nil {
		return nil, err
	}

	ctx, batal := context.WithCancel(context.Background())
	k := &Lock{store: s, pemilik: aku, batal: batal}
	go k.ticking(ctx)
	return k, nil
}

func (k *Lock) ticking(ctx context.Context) {
	t := time.NewTicker(Detak)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-t.C:
			// Owner-fenced: if the lock has been seized by someone else we STOP and say
			// so — extending a lock that is not ours leaves two runners both believing
			// they are entitled.
			res, err := k.store.db.Exec(
				`UPDATE kunci SET detak_pada = ? WHERE id = 1 AND pemilik = ?`,
				time.Now().Unix(), k.pemilik)
			if err != nil {
				log.Printf("PERINGATAN: detak kunci failed: %v", err)
				continue
			}
			if n, _ := res.RowsAffected(); n == 0 {
				log.Printf("PERINGATAN: kunci sudah bukan milik kita lagi — berhenti ticking")
				return
			}
		}
	}
}

func (k *Lock) Release() {
	if k == nil {
		return
	}
	k.batal()
	// The same owner fence: a former owner must not clear the new owner's lock.
	_, _ = k.store.db.Exec(`UPDATE kunci SET pemilik = NULL WHERE id = 1 AND pemilik = ?`, k.pemilik)
}
