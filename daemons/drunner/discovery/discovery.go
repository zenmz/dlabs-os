// Package temu menemukan unit dari manifest paket dan direktori units.d.
//
// BATAS YANG DINYATAKAN: paket ini tidak tahu apa pun tentang proses yang
// sedang hidup, tidak membaca state, dan tidak menjalankan build. Ia menjawab
// satu pertanyaan saja: "apa yang dideklarasikan repo ini hari ini".
package discovery

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"

	"drunnerd/unit"
)

// Source adalah lima tempat unit dideklarasikan. Tiga yang pertama menyalin
// glob DaemonManager::discover() persis, termasuk urutannya.
type Source struct {
	Pola string
	Origin unit.Origin
}

func source(akar string) []Source {
	return []Source{
		{filepath.Join(akar, "widgets/*/manifest.json"), unit.AsalWidget},
		{filepath.Join(akar, "plugins/*/manifest.json"), unit.AsalPlugin},
		{filepath.Join(akar, "daemons/*/manifest.json"), unit.AsalCore},
		{filepath.Join(akar, "daemons/drunner/units.d/*.json"), unit.AsalRepo},
		{filepath.Join(akar, "storage/daemons/drunner/units.d/*.json"), unit.AsalRuntime},
	}
}

type Result struct {
	Unit []unit.Unit
}

// Discover mengembalikan seluruh unit dalam urutan yang stabil (slug menaik).
//
// Slug yang dideklarasikan dua manifest membuat KEDUANYA ditandai rusak, bukan
// yang belakangan menang. Di PHP, tabrakan slug adalah assignment map biasa —
// sebuah plugin bisa membajak daemon widget tanpa satu pun peringatan, dan
// yang menang ditentukan urutan glob. Menjalankan salah satunya berarti
// menjalankan sesuatu yang tak pernah diputuskan siapa pun.
func Discover(akar string) (Result, error) {
	var semua []unit.Unit

	for _, s := range source(akar) {
		berkas, err := filepath.Glob(s.Pola)
		if err != nil {
			return Result{}, fmt.Errorf("glob %s: %w", s.Pola, err)
		}
		sort.Strings(berkas)
		for _, b := range berkas {
			isi, err := os.ReadFile(b)
			if err != nil {
				semua = append(semua, unit.Unit{
					Slug:         unit.FallbackName(b, s.Origin),
					Origin:         s.Origin,
					PathManifest: b,
					Broken:        fmt.Sprintf("manifest tak terbaca: %v", err),
				})
				continue
			}
			semua = append(semua, unit.FromManifest(akar, b, s.Origin, isi)...)
		}
	}

	// Manifest tanpa blok daemon sama sekali menghasilkan nol unit; itu bukan
	// kesalahan dan tak dilaporkan (sebagian besar plugin memang tak berdaemon).

	perSlug := map[string][]int{}
	for i, u := range semua {
		perSlug[u.Slug] = append(perSlug[u.Slug], i)
	}
	for slug, idx := range perSlug {
		if len(idx) < 2 {
			continue
		}
		var path []string
		for _, i := range idx {
			path = append(path, semua[i].PathManifest)
		}
		for _, i := range idx {
			semua[i].Broken = join(semua[i].Broken,
				fmt.Sprintf("slug %q dideklarasikan %d manifest sekaligus (%v) — tak satu pun dijalankan sampai bentrokannya diselesaikan",
					slug, len(idx), path))
		}
	}

	sort.SliceStable(semua, func(i, j int) bool { return semua[i].Slug < semua[j].Slug })
	return Result{Unit: semua}, nil
}

func join(a, b string) string {
	if a == "" {
		return b
	}
	return a + "; " + b
}

// Find mengembalikan unit berslug tertentu.
func (h Result) Find(slug string) (unit.Unit, bool) {
	for _, u := range h.Unit {
		if u.Slug == slug {
			return u, true
		}
	}
	return unit.Unit{}, false
}

// Valid mengembalikan hanya unit yang layak dijalankan.
func (h Result) Valid() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if u.Valid() {
			out = append(out, u)
		}
	}
	return out
}

// Broken mengembalikan unit yang TIDAK layak running, supaya pemanggil bisa
// melaporkannya. Tak ada jalur di paket ini yang membuang unit rusak diam-diam.
func (h Result) Broken() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if !u.Valid() {
			out = append(out, u)
		}
	}
	return out
}
