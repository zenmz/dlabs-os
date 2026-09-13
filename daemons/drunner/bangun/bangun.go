// Package bangun menjalankan langkah build sebuah unit.
//
// Perilakunya menyalin DaemonManager::build() supaya artefak yang dihasilkan
// runner dan yang dihasilkan `php artisan daemon:sync` identik: cwd selalu
// {SOURCE} (field cwd manifest hanya berlaku saat RUNTIME, bukan saat build),
// PATH memakai PathBuild, dan perintahnya dijalankan lewat shell karena
// manifest yang ada memuat kutipan seperti -ldflags="-s -w".
package bangun

import (
	"context"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"

	"drunnerd/unit"
)

// Harus sama dengan DaemonManager::BUILD_TIMEOUT_SECONDS di PHP. Ini pagar terhadap
// build yang menggantung, bukan anggaran kecepatan: satu-satunya daemon Rust di sini
// dikompilasi --release dengan LTO, dan dari cache dingin itu melewati sepuluh menit.
const TenggatPerPerintah = 3600 * time.Second

type Hasil struct {
	Dijalankan bool // false = dilewati karena artefaknya sudah ada
	Alasan     string
}

// Bangun menyiapkan artefak unit. Mengembalikan Dijalankan=false kalau `ready`
// menunjuk berkas yang sudah ada dan paksa=false.
func Bangun(ctx context.Context, akar string, u unit.Unit, paksa bool) (Hasil, error) {
	sumber := unit.SumberDaemon(akar, u.PathManifest, u.Slug)
	runtime := filepath.Join(akar, "storage", "daemons", u.Slug)

	if err := os.MkdirAll(runtime, 0o755); err != nil {
		return Hasil{}, fmt.Errorf("siapkan runtime dir: %w", err)
	}

	// Unit tanpa langkah build tak perlu folder source sama sekali, dan
	// menuntutnya ada akan menolak seluruh kelas unit yang sah: dropin di
	// units.d/ menjalankan perintah yang sudah terpasang di mesin (php artisan
	// queue:work, reverb) dan tak punya daemons/{slug}/ untuk dibangun.
	// Diperiksa lebih dulu karena pemeriksaan sumber di bawah ada untuk memberi
	// galat yang jelas pada build yang MEMANG akan dijalankan — bukan sebagai
	// syarat menjalankan proses.
	if len(u.Build) == 0 {
		return Hasil{Dijalankan: false, Alasan: "tak ada langkah build"}, nil
	}

	if st, err := os.Stat(sumber); err != nil || !st.IsDir() {
		return Hasil{}, fmt.Errorf("source daemon tak ditemukan: %s", sumber)
	}

	if !paksa && u.Ready != "" {
		if _, err := os.Stat(u.Ready); err == nil {
			return Hasil{Dijalankan: false, Alasan: "artefak sudah ada: " + u.Ready}, nil
		}
	}

	for _, c := range u.Build {
		cctx, batal := context.WithTimeout(ctx, TenggatPerPerintah)
		argv := shellCommand(c)
		cmd := exec.CommandContext(cctx, argv[0], argv[1:]...)
		cmd.Dir = sumber
		cmd.Env = append(os.Environ(), "PATH="+unit.PathBuild())
		out, err := cmd.CombinedOutput()
		batal()
		if err != nil {
			return Hasil{Dijalankan: true}, fmt.Errorf("build %s gagal pada %q:\n%s", u.Slug, c, strings.TrimSpace(string(out)))
		}
	}

	return Hasil{Dijalankan: true}, nil
}
