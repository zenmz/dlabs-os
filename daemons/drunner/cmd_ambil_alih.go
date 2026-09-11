package main

import (
	"flag"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"strings"

	"drunnerd/awasi"
	"drunnerd/keadaan"
	"drunnerd/temu"
)

// cmdAmbilAlih memindahkan satu unit dari launchd ke runner.
//
// Perpindahan dilakukan SATU UNIT PADA SATU WAKTU dan bisa dibatalkan, bukan
// sekali tukar untuk tujuh daemon: selama masa transisi, unit yang belum
// diambil alih masih dijalankan plist-nya sendiri, dan menjalankan salinan
// kedua berarti dua metricsd berebut port 3030.
func cmdAmbilAlih(args []string) int {
	fs := flag.NewFlagSet("ambil-alih", flag.ContinueOnError)
	u := flagUmum(fs)
	kering := fs.Bool("dry-run", false, "tampilkan yang akan dikerjakan, jangan kerjakan")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return gagal("sebutkan satu unit: drunnerd ambil-alih <unit>")
	}
	slug := fs.Arg(0)

	akar, runtimeDir, err := u.selesaikan()
	if err != nil {
		return gagal("%v", err)
	}

	hasil, err := temu.Temukan(akar)
	if err != nil {
		return gagal("%v", err)
	}
	x, ada := hasil.Cari(slug)
	if !ada {
		return gagal("unit %q tak ditemukan di manifest mana pun", slug)
	}
	if !x.Sah() {
		return gagal("unit %q rusak, tak boleh diambil alih: %s", slug, x.Rusak)
	}

	label := awasi.PrefixLabel + slug
	plist := awasi.PathPlist(slug)
	adaPlist := berkasAda(plist)

	fmt.Printf("unit    : %s (%s)\n", slug, x.Asal)
	fmt.Printf("program : %s\n", strings.Join(x.Program, " "))
	if adaPlist {
		fmt.Printf("launchd : %s akan di-bootout, plist-nya dihapus\n", label)
	} else {
		fmt.Printf("launchd : tak ada plist %s — tak ada yang perlu dibongkar\n", label)
	}
	if *kering {
		fmt.Println("\n(dry-run — tak ada yang dikerjakan)")
		return exitOK
	}

	if adaPlist {
		// bootout dibiarkan gagal: job yang memang sudah tak ter-load
		// mengembalikan galat, dan itu bukan kegagalan pengambilalihan.
		jalankanLaunchctl("bootout", fmt.Sprintf("gui/%d/%s", os.Getuid(), label))
		if err := os.Remove(plist); err != nil && !os.IsNotExist(err) {
			return gagal("hapus plist: %v", err)
		}
		fmt.Printf("plist dihapus: %s\n", plist)
	}

	store, err := keadaan.Buka(runtimeDir)
	if err != nil {
		return gagal("%v", err)
	}
	defer store.Close()
	if err := store.SetDikelola(slug, true); err != nil {
		return gagal("tandai dikelola: %v", err)
	}

	k, err := klienDari(u)
	if err != nil {
		fmt.Printf("\nditandai dikelola, tapi runner tak bisa dihubungi (%v).\n"+
			"Unit akan menyala pada `drunnerd serve` berikutnya.\n", err)
		return exitOK
	}
	var r awasi.Ringkas
	if err := k.panggil(http.MethodPost, "/units/"+slug+"/start", &r); err != nil {
		return gagal("runner menolak menjalankan: %v", err)
	}
	fmt.Printf("\n%s sekarang dijalankan runner: %s (pid %d)\n", slug, r.Status, r.PID)
	fmt.Printf("membatalkan: drunnerd kembalikan %s && php artisan daemon:sync --slug=%s\n", slug, slug)
	return exitOK
}

func cmdKembalikan(args []string) int {
	fs := flag.NewFlagSet("kembalikan", flag.ContinueOnError)
	u := flagUmum(fs)
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}
	if fs.NArg() != 1 {
		return gagal("sebutkan satu unit: drunnerd kembalikan <unit>")
	}
	slug := fs.Arg(0)

	_, runtimeDir, err := u.selesaikan()
	if err != nil {
		return gagal("%v", err)
	}

	if k, err := klienDari(u); err == nil {
		var r awasi.Ringkas
		if err := k.panggil(http.MethodPost, "/units/"+slug+"/stop", &r); err != nil {
			fmt.Fprintf(os.Stderr, "peringatan: runner tak bisa menghentikan %s: %v\n", slug, err)
		}
	}

	store, err := keadaan.Buka(runtimeDir)
	if err != nil {
		return gagal("%v", err)
	}
	defer store.Close()
	if err := store.SetDikelola(slug, false); err != nil {
		return gagal("%v", err)
	}

	fmt.Printf("%s dilepas dari runner.\n\n"+
		"Plist launchd-nya BELUM dipulihkan — runner sengaja tidak menulis plist,\n"+
		"supaya hanya ada satu yang berwenang atas berkas itu. Pulihkan dengan:\n\n"+
		"    php artisan daemon:sync --slug=%s\n", slug, slug)
	return exitOK
}

func berkasAda(p string) bool {
	_, err := os.Stat(p)
	return err == nil
}

func jalankanLaunchctl(args ...string) {
	out, err := exec.Command("launchctl", args...).CombinedOutput()
	if err != nil {
		fmt.Fprintf(os.Stderr, "launchctl %s: %v %s\n", strings.Join(args, " "), err, strings.TrimSpace(string(out)))
	}
}
