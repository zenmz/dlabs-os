package main

import (
	"flag"
	"fmt"
	"os"
	"regexp"
	"sort"
	"strconv"
	"strings"

	"drunnerd/discovery"
	"drunnerd/ordering"
)

var portPattern = regexp.MustCompile(`:(\d{2,5})\b`)

// cmdDoctor memeriksa manifest tanpa menjalankan apa pun.
//
// Ia sengaja read-only dan bisa dijalankan saat runner mati: gunanya menjawab
// "apakah yang tertulis masuk akal", bukan "apakah yang berjalan sehat".
func cmdDoctor(args []string) int {
	fs := flag.NewFlagSet("doctor", flag.ContinueOnError)
	u := commonFlags(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	akar, _, err := u.resolve()
	if err != nil {
		return failed("%v", err)
	}

	hasil, err := discovery.Discover(akar)
	if err != nil {
		return failed("%v", err)
	}

	masalah := 0
	fmt.Printf("akar   : %s\n", akar)
	fmt.Printf("unit   : %d ditemukan (%d sah, %d rusak)\n\n",
		len(hasil.Unit), len(hasil.Valid()), len(hasil.Broken()))

	if r := hasil.Broken(); len(r) > 0 {
		fmt.Println("UNIT RUSAK — tidak akan dijalankan:")
		for _, x := range r {
			fmt.Printf("  %-16s %s\n", x.Slug, x.Broken)
			fmt.Printf("  %-16s %s\n", "", x.PathManifest)
			masalah++
		}
		fmt.Println()
	}

	if _, hilang, err := ordering.Order(hasil.Valid()); err != nil {
		fmt.Printf("LINGKARAN requires: %v\n\n", err)
		masalah++
	} else if len(hilang) > 0 {
		fmt.Println("requires menunjuk unit yang tak ada (unit tetap dijalankan, urutannya saja yang tak dijamin):")
		kunci := make([]string, 0, len(hilang))
		for k := range hilang {
			kunci = append(kunci, k)
		}
		sort.Strings(kunci)
		for _, k := range kunci {
			fmt.Printf("  %-16s -> %s\n", k, strings.Join(hilang[k], ", "))
		}
		fmt.Println()
	}

	// Tabrakan port dibaca dari field "port" yang dideklarasikan kalau ada, dan
	// baru jatuh ke dugaan-dari-argv kalau tidak.
	//
	// Bedanya bukan kosmetik. Dugaan dari argv menyapu tiap angka dua sampai
	// lima digit yang mengikuti titik dua — termasuk yang bukan port sama
	// sekali. Deklarasi menjawab pertanyaan yang benar, dan sejak {PORT} bisa
	// dipakai di argv, deklarasi itu juga yang benar-benar menjalankan daemonnya.
	pemilik := map[string][]string{}
	tebakan := map[string]bool{}
	for _, x := range hasil.Valid() {
		if x.Port > 0 {
			p := strconv.Itoa(x.Port)
			pemilik[p] = append(pemilik[p], x.Slug)
			continue
		}
		for _, a := range x.Program {
			if !strings.Contains(a, ":") {
				continue
			}
			for _, m := range portPattern.FindAllStringSubmatch(a, -1) {
				pemilik[m[1]] = append(pemilik[m[1]], x.Slug)
				tebakan[m[1]] = true
			}
		}
	}
	var bentrok []string
	for port, daftar := range pemilik {
		uniq := dedupe(daftar)
		if len(uniq) > 1 {
			tanda := ""
			if tebakan[port] {
				// Dinyatakan per baris, bukan sekali di judul: satu bentrokan
				// bisa melibatkan unit yang mendeklarasikan portnya dan unit
				// yang portnya ditebak, dan keduanya tak sama kuat.
				tanda = " (sebagian DUGAAN dari argv)"
			}
			bentrok = append(bentrok, fmt.Sprintf("  port %s: %s%s", port, strings.Join(uniq, ", "), tanda))
		}
	}
	if len(bentrok) > 0 {
		sort.Strings(bentrok)
		fmt.Println("tabrakan port:")
		fmt.Println(strings.Join(bentrok, "\n"))
		fmt.Println()
		masalah++
	}

	// Socket dibaca hanya dari deklarasi. Menebaknya dari argv berarti menyapu
	// tiap path yang berakhiran .sock, termasuk yang cuma dibaca, bukan dibuka.
	pemilikSock := map[string][]string{}
	for _, x := range hasil.Valid() {
		if x.Socket != "" {
			pemilikSock[x.Socket] = append(pemilikSock[x.Socket], x.Slug)
		}
	}
	var bentrokSock []string
	for sock, daftar := range pemilikSock {
		if uniq := dedupe(daftar); len(uniq) > 1 {
			bentrokSock = append(bentrokSock, fmt.Sprintf("  %s: %s", sock, strings.Join(uniq, ", ")))
		}
	}
	if len(bentrokSock) > 0 {
		sort.Strings(bentrokSock)
		fmt.Println("tabrakan socket:")
		fmt.Println(strings.Join(bentrokSock, "\n"))
		fmt.Println()
		masalah++
	}

	if masalah == 0 {
		fmt.Println("tak ada masalah yang bisa ditemukan dari manifest.")
		fmt.Println("BATAS: doctor tidak menjalankan apa pun, jadi ia tak bisa menjawab")
		fmt.Println("apakah program yang disebut benar-benar bisa berjalan, ia tak")
		fmt.Println("melihat port yang dipakai proses di luar runner, dan ia tak menilai")
		fmt.Println("apakah sebuah jadwal masuk akal — hanya apakah ia bisa diurai.")
		return exitOK
	}
	fmt.Fprintf(os.Stderr, "%d masalah ditemukan.\n", masalah)
	return exitError
}

func dedupe(s []string) []string {
	lihat := map[string]bool{}
	var out []string
	for _, v := range s {
		if !lihat[v] {
			lihat[v] = true
			out = append(out, v)
		}
	}
	sort.Strings(out)
	return out
}
