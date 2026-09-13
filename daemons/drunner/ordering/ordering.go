// Package urut menyusun urutan start dari `requires`.
//
// BATAS YANG DINYATAKAN: urutan di sini adalah urutan MEMULAI, bukan jaminan
// kesiapan. `requires` menjamin B disuruh running setelah A disuruh running; ia
// tidak menjamin A sudah siap melayani saat B menyala. Yang menjamin kesiapan
// adalah health check A, dan itu sengaja dipisah: unit yang menunggu
// kesiapan pendahulunya tanpa batas akan menggantung selamanya kalau
// pendahulunya memang tak pernah sehat.
package ordering

import (
	"fmt"
	"sort"
	"strings"

	"drunnerd/unit"
)

// Order mengembalikan slug dalam urutan aman untuk dimulai. Menghentikan
// dilakukan dalam urutan terbalik.
//
// Dependensi ke unit yang tidak ada BUKAN galat: paket bisa dicopot sementara
// paket lain masih menyebutnya. Ia dilaporkan lewat `hilang` supaya pemanggil
// bisa mencetaknya — diabaikan diam-diam akan terbaca sebagai "urutannya sudah
// dijamin" atas jaminan yang tak pernah ada.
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
			// Siklusnya DISEBUT, bukan cuma "ada lingkaran": tanpa jalurnya,
			// yang membacanya harus menelusuri sendiri seluruh manifest.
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

// Reverse mengembalikan salinan terbalik — urutan menghentikan.
func Reverse(s []string) []string {
	out := make([]string, len(s))
	for i, v := range s {
		out[len(s)-1-i] = v
	}
	return out
}
