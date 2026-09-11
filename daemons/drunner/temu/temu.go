// Package temu menemukan unit dari manifest paket dan direktori units.d.
//
// BATAS YANG DINYATAKAN: paket ini tidak tahu apa pun tentang proses yang
// sedang hidup, tidak membaca state, dan tidak menjalankan build. Ia menjawab
// satu pertanyaan saja: "apa yang dideklarasikan repo ini hari ini".
package temu

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"

	"drunnerd/unit"
)

// Sumber adalah lima tempat unit dideklarasikan. Tiga yang pertama menyalin
// glob DaemonManager::discover() persis, termasuk urutannya.
type Sumber struct {
	Pola string
	Asal unit.Asal
}

func sumber(akar string) []Sumber {
	return []Sumber{
		{filepath.Join(akar, "widgets/*/manifest.json"), unit.AsalWidget},
		{filepath.Join(akar, "plugins/*/manifest.json"), unit.AsalPlugin},
		{filepath.Join(akar, "daemons/*/manifest.json"), unit.AsalCore},
		{filepath.Join(akar, "daemons/drunner/units.d/*.json"), unit.AsalRepo},
		{filepath.Join(akar, "storage/daemons/drunner/units.d/*.json"), unit.AsalRuntime},
	}
}

type Hasil struct {
	Unit []unit.Unit
}

// Temukan mengembalikan seluruh unit dalam urutan yang stabil (slug menaik).
//
// Slug yang dideklarasikan dua manifest membuat KEDUANYA ditandai rusak, bukan
// yang belakangan menang. Di PHP, tabrakan slug adalah assignment map biasa —
// sebuah plugin bisa membajak daemon widget tanpa satu pun peringatan, dan
// yang menang ditentukan urutan glob. Menjalankan salah satunya berarti
// menjalankan sesuatu yang tak pernah diputuskan siapa pun.
func Temukan(akar string) (Hasil, error) {
	var semua []unit.Unit

	for _, s := range sumber(akar) {
		berkas, err := filepath.Glob(s.Pola)
		if err != nil {
			return Hasil{}, fmt.Errorf("glob %s: %w", s.Pola, err)
		}
		sort.Strings(berkas)
		for _, b := range berkas {
			isi, err := os.ReadFile(b)
			if err != nil {
				semua = append(semua, unit.Unit{
					Slug:         unit.NamaCadangan(b, s.Asal),
					Asal:         s.Asal,
					PathManifest: b,
					Rusak:        fmt.Sprintf("manifest tak terbaca: %v", err),
				})
				continue
			}
			semua = append(semua, unit.DariManifest(akar, b, s.Asal, isi)...)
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
			semua[i].Rusak = gabung(semua[i].Rusak,
				fmt.Sprintf("slug %q dideklarasikan %d manifest sekaligus (%v) — tak satu pun dijalankan sampai bentrokannya diselesaikan",
					slug, len(idx), path))
		}
	}

	sort.SliceStable(semua, func(i, j int) bool { return semua[i].Slug < semua[j].Slug })
	return Hasil{Unit: semua}, nil
}

func gabung(a, b string) string {
	if a == "" {
		return b
	}
	return a + "; " + b
}

// Cari mengembalikan unit berslug tertentu.
func (h Hasil) Cari(slug string) (unit.Unit, bool) {
	for _, u := range h.Unit {
		if u.Slug == slug {
			return u, true
		}
	}
	return unit.Unit{}, false
}

// Sah mengembalikan hanya unit yang layak dijalankan.
func (h Hasil) Sah() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if u.Sah() {
			out = append(out, u)
		}
	}
	return out
}

// Rusak mengembalikan unit yang TIDAK layak jalan, supaya pemanggil bisa
// melaporkannya. Tak ada jalur di paket ini yang membuang unit rusak diam-diam.
func (h Hasil) Rusak() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if !u.Sah() {
			out = append(out, u)
		}
	}
	return out
}
