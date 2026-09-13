// Package ordering derives start order from `requires`.
//
// STATED LIMIT: the order here is STARTING order, not a readiness guarantee. `requires`
// guarantees B is told to start after A is told to start; it does not guarantee A is ready
// to serve by the time B comes up. Readiness is guaranteed by A's health check, and the
// separation is deliberate: a unit that waits without bound on its prerequisite's readiness
// hangs forever when that prerequisite never becomes healthy.
package ordering

import (
	"fmt"
	"sort"
	"strings"

	"drunnerd/unit"
)

// Order returns the slugs in an order safe to start in. Stopping happens in reverse.
//
// A dependency on a unit that does not exist is NOT an error: a package can be uninstalled
// while another still names it. It is reported through `hilang` so the caller can print it
// — silently ignoring it would read as "the order is guaranteed" on a guarantee that never
// existed.
func Order(unit []unit.Unit) (urut []string, hilang map[string][]string, err error) {
	ada := map[string]bool{}
	butuh := map[string][]string{}
	var slug []string

	for _, u := range unit {
		ada[u.Slug] = true
		slug = append(slug, u.Slug)
	}
	sort.Strings(slug)

	hilang = map[string][]string{}
	for _, u := range unit {
		for _, b := range u.Butuh {
			if !ada[b] {
				hilang[u.Slug] = append(hilang[u.Slug], b)
				continue
			}
			butuh[u.Slug] = append(butuh[u.Slug], b)
		}
	}

	const (
		belum      = 0
		dikunjungi = 1
		selesai    = 2
	)
	tanda := map[string]int{}
	var jalur []string

	var kunjungi func(s string) error
	kunjungi = func(s string) error {
		switch tanda[s] {
		case selesai:
			return nil
		case dikunjungi:
			// The cycle is NAMED, not merely "there is a cycle": without its path,
			// whoever reads it has to walk every manifest by hand.
			mulai := 0
			for i, j := range jalur {
				if j == s {
					mulai = i
					break
				}
			}
			return fmt.Errorf("requires membentuk lingkaran: %s -> %s", strings.Join(jalur[mulai:], " -> "), s)
		}

		tanda[s] = dikunjungi
		jalur = append(jalur, s)

		anak := append([]string(nil), butuh[s]...)
		sort.Strings(anak)
		for _, b := range anak {
			if err := kunjungi(b); err != nil {
				return err
			}
		}

		jalur = jalur[:len(jalur)-1]
		tanda[s] = selesai
		urut = append(urut, s)
		return nil
	}

	for _, s := range slug {
		if err := kunjungi(s); err != nil {
			return nil, hilang, err
		}
	}
	return urut, hilang, nil
}

// Reverse returns a reversed copy — the stopping order.
func Reverse(s []string) []string {
	out := make([]string, len(s))
	for i, v := range s {
		out[len(s)-1-i] = v
	}
	return out
}
