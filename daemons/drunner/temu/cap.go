package temu

import (
	"drunnerd/jadwal"

	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"sort"

	"drunnerd/unit"
)

// Cap meringkas SELURUH hasil discovery jadi satu string, supaya pemindai bisa
// menjawab "ada yang berubah?" tanpa menyentuh satu proses pun.
//
// Ia sengaja LEBIH LUAS dari Unit.Sidik(). Sidik hanya memuat hal yang menuntut
// proses dijalankan ulang (argv, cwd, env); cap juga memuat kebijakan restart,
// health, rotasi log, requires, port, dan socket. Sebabnya: mengubah
// health.failures memang tidak boleh merestart apa pun, tapi perubahan itu tetap
// harus TERPASANG. Pemindai yang membandingkan sidik saja tak akan pernah
// memanggil Muat untuk perubahan semacam itu, dan nilai barunya tak pernah
// berlaku sampai ada yang merestart runner dengan tangan — tanpa satu galat pun.
//
// Cap tidak memuat waktu-ubah berkas. Menyimpan ulang manifest tanpa mengubah
// isinya tak boleh menggerakkan apa pun.
func Cap(h Hasil) string {
	hs := sha256.New()
	// Unit sudah diurutkan menurut slug oleh Temukan, tapi cap tak boleh
	// bergantung pada janji pemanggil: cap yang goyah oleh urutan membuat tiap
	// tick terlihat seperti perubahan, dan runner memasang ulang segalanya
	// berulang-ulang.
	for _, u := range urutSlug(h.Unit) {
		fmt.Fprintf(hs, "slug=%s asal=%s manifest=%s\n", u.Slug, u.Asal, u.PathManifest)
		fmt.Fprintf(hs, "sidik=%s rusak=%s\n", u.Sidik(), u.Rusak)
		fmt.Fprintf(hs, "kebijakan=%s\n", capKebijakan(u))
	}
	return hex.EncodeToString(hs.Sum(nil))[:16]
}

func capKebijakan(u unit.Unit) string {
	h := sha256.New()
	fmt.Fprintf(h, "tipe=%s aktif=%t restart=%s\n", u.Tipe, u.Aktif, u.Restart)
	fmt.Fprintf(h, "backoff=%v/%v/%v\n", u.Backoff.Min, u.Backoff.Max, u.Backoff.Faktor)
	fmt.Fprintf(h, "crash=%d/%v\n", u.CrashLoop.Restart, u.CrashLoop.Jendela)
	fmt.Fprintf(h, "stop=%d/%v\n", u.SinyalStop, u.TenggatStop)
	fmt.Fprintf(h, "log=%d/%d\n", u.Log.UkuranMaks, u.Log.Simpan)
	fmt.Fprintf(h, "port=%d socket=%s\n", u.Port, u.Socket)
	fmt.Fprintf(h, "build=%q ready=%s\n", u.Build, u.Ready)
	// Butuh berpengaruh pada urutan start, jadi perubahannya harus terbaca.
	// Urutannya bermakna di sini (ia daftar, bukan himpunan) dan tidak disortir.
	fmt.Fprintf(h, "butuh=%q\n", u.Butuh)
	if u.Sehat == nil {
		fmt.Fprint(h, "sehat=-\n")
	} else {
		s := u.Sehat
		fmt.Fprintf(h, "sehat=%s %s %s %q %v/%v/%v %s %d\n",
			s.Jenis, s.URL, s.Alamat, s.Perintah,
			s.Interval, s.Tenggat, s.Tenggang, s.SaatGagal, s.Ambang)
	}
	fmt.Fprintf(h, "jadwal=%s\n", capJadwal(u.Jadwal))
	return hex.EncodeToString(h.Sum(nil))[:16]
}

// capJadwal memakai bentuk terbaca jadwal, bukan peta mentahnya. Peta Go tak
// berurutan, dan %v atasnya menghasilkan string yang berbeda antar-iterasi —
// cap yang memuatnya berubah tiap tick tanpa ada yang menyunting apa pun.
func capJadwal(j *jadwal.Jadwal) string {
	if j == nil {
		return "-"
	}
	return j.String()
}

// urutSlug mengembalikan salinan yang terurut — cap tak boleh bergantung pada
// janji pemanggil bahwa masukannya sudah rapi.
func urutSlug(u []unit.Unit) []unit.Unit {
	out := append([]unit.Unit(nil), u...)
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].Slug != out[j].Slug {
			return out[i].Slug < out[j].Slug
		}
		return out[i].PathManifest < out[j].PathManifest
	})
	return out
}
