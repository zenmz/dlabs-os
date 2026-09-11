package unit

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// Token menyalin persis DaemonManager::tokens() di PHP. Nilainya bergantung
// slug, jadi dua unit dari satu manifest (blok `daemon` + entri `daemons[]`)
// memakai SOURCE dan RUNTIME yang berbeda.
func Token(akar, pathManifest, slug string) map[string]string {
	return map[string]string{
		"{ROOT}":    akar,
		"{SOURCE}":  SumberDaemon(akar, pathManifest, slug),
		"{RUNTIME}": filepath.Join(akar, "storage", "daemons", slug),
		"{HOME}":    Home(),
		"{UID}":     strconv.Itoa(os.Getuid()),
	}
}

// SumberDaemon menentukan {SOURCE} dari LETAK manifest, bukan dari slug —
// source daemon milik paket tinggal di dalam folder paketnya sendiri.
//
// Pasangannya di PHP: DaemonManager::sourceFor(). Ketiga cabangnya harus tetap
// sama: di mesin tanpa drunnerd, plist yang dirender PHP-lah yang menjalankan
// daemon, dan cabang yang menyimpang cuma terasa di mesin yang tak dipakai.
func SumberDaemon(akar, pathManifest, slug string) string {
	dir := filepath.Dir(pathManifest)

	switch filepath.Dir(dir) {
	case filepath.Join(akar, "daemons"):
		return dir // daemon core: folder manifestnya sendiri
	case filepath.Join(akar, "plugins"), filepath.Join(akar, "widgets"):
		return filepath.Join(dir, "daemon", slug)
	default:
		return filepath.Join(akar, "daemons", slug) // dropin units.d
	}
}

func Home() string {
	if h := os.Getenv("HOME"); h != "" {
		return h
	}
	h, _ := os.UserHomeDir()
	return h
}

// ganti meniru strtr() PHP: satu lintasan, TIDAK rekursif (hasil substitusi tak
// disubstitusi ulang), dan token yang tak dikenal dibiarkan apa adanya.
func ganti(s string, tok map[string]string) string {
	pasangan := make([]string, 0, len(tok)*2)
	for k, v := range tok {
		pasangan = append(pasangan, k, v)
	}
	return strings.NewReplacer(pasangan...).Replace(s)
}

// PathBuild menyusun PATH untuk menjalankan perintah build, menyalin
// DaemonManager::buildPath().
//
// Node dipilih dengan mengambil entri TERAKHIR hasil glob yang tersortir —
// yakni terakhir secara ALFABETIS, bukan versi semver tertinggi (v9 > v10 di
// urutan alfabetis). Itu perilaku PHP-nya, dan disalin apa adanya supaya build
// di sini memakai toolchain yang sama dengan build lewat `daemon:sync`;
// memperbaikinya di satu sisi saja membuat dua jalur build memakai node berbeda.
func PathBuild() string {
	home := Home()
	var bagian []string

	if home != "" {
		if kandidat, _ := filepath.Glob(filepath.Join(home, ".nvm/versions/node/*/bin")); len(kandidat) > 0 {
			bagian = append(bagian, kandidat[len(kandidat)-1])
		}
		if st, err := os.Stat(filepath.Join(home, ".cargo/bin")); err == nil && st.IsDir() {
			bagian = append(bagian, filepath.Join(home, ".cargo/bin"))
		}
	}

	bagian = append(bagian,
		"/opt/homebrew/bin",
		"/opt/homebrew/opt/php@8.5/bin",
		"/usr/local/go/bin",
	)

	if p := os.Getenv("PATH"); p != "" {
		bagian = append(bagian, p)
	} else {
		bagian = append(bagian, "/usr/bin:/bin:/usr/sbin:/sbin")
	}

	return strings.Join(bagian, ":")
}

// PathRuntime menyalin DaemonManager::runtimePath() — konstan, tanpa node/cargo/go.
// Boleh ditimpa `env.PATH` di manifest, sama seperti di plist.
const PathRuntime = "/opt/homebrew/bin:/opt/homebrew/opt/php@8.5/bin:/usr/bin:/bin:/usr/sbin:/sbin"

// AkarRepo menentukan akar repo dari path executable, dengan naik sampai
// menemukan penanda yang hanya ada di akar. Dipakai sebagai bawaan supaya
// runner yang dijalankan launchd tak bergantung pada cwd.
func AkarRepo(mulai string) (string, bool) {
	d := mulai
	for i := 0; i < 12; i++ {
		if adaSemua(d, "artisan", "daemons", "composer.json") {
			return d, true
		}
		induk := filepath.Dir(d)
		if induk == d {
			break
		}
		d = induk
	}
	return "", false
}

func adaSemua(dir string, nama ...string) bool {
	for _, n := range nama {
		if _, err := os.Stat(filepath.Join(dir, n)); err != nil {
			return false
		}
	}
	return true
}
