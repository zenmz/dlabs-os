// Package discovery finds units from package manifests and the units.d directories.
//
// STATED LIMIT: this package knows nothing about live processes, reads no state, and runs no
// builds. It answers one question only: "what does this repo declare today".
package discovery

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"

	"drunnerd/unit"
)

// Source lists the five places units are declared. The first three mirror the globs in
// DaemonManager::discover() exactly, order included.
type Source struct {
	Pola   string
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

// Discover returns every unit in a stable order (slug ascending).
//
// A slug declared by two manifests marks BOTH broken rather than letting the later one win.
// In PHP a slug collision is an ordinary map assignment — a plugin could hijack a widget's
// daemon without a single warning, and which one wins is decided by glob order. Running
// either of them means running something nobody ever decided on.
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
					Origin:       s.Origin,
					PathManifest: b,
					Broken:       fmt.Sprintf("manifest tak terbaca: %v", err),
				})
				continue
			}
			semua = append(semua, unit.FromManifest(akar, b, s.Origin, isi)...)
		}
	}

	// A manifest with no daemon block at all yields zero units; that is not an error and is
	// not reported (most plugins genuinely have no daemon).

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

// Find returns the unit with the given slug.
func (h Result) Find(slug string) (unit.Unit, bool) {
	for _, u := range h.Unit {
		if u.Slug == slug {
			return u, true
		}
	}
	return unit.Unit{}, false
}

// Valid returns only the units fit to run.
func (h Result) Valid() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if u.Valid() {
			out = append(out, u)
		}
	}
	return out
}

// Broken returns the units NOT fit to run, so the caller can report them. No path in this
// package discards a broken unit silently.
func (h Result) Broken() []unit.Unit {
	var out []unit.Unit
	for _, u := range h.Unit {
		if !u.Valid() {
			out = append(out, u)
		}
	}
	return out
}
