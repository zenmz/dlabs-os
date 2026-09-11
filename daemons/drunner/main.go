// drunnerd — satu runner untuk semua proses DLabsOS.
//
// Ia menemukan sendiri apa yang bisa dijalankan (manifest core, plugin, widget,
// dan direktori units.d), menjalankannya, mengawasinya, dan menyajikan
// keadaannya lewat HTTP. Tujuannya menyisakan SATU plist launchd di mesin ini,
// menggantikan satu plist per daemon.
package main

import (
	"flag"
	"fmt"
	"os"
	"path/filepath"

	"drunnerd/awasi"
	"drunnerd/unit"
)

const version = "0.1.0-dev"

const (
	exitOK       = 0
	exitError    = 1
	exitUsage    = 2
	exitKunciAda = 3
)

var subAktif = "drunnerd"

func main() { os.Exit(run(os.Args[1:])) }

func run(args []string) int {
	if len(args) == 0 {
		usage()
		return exitUsage
	}
	sub, sisa := args[0], args[1:]
	subAktif = sub

	switch sub {
	case "serve":
		return cmdServe(sisa)
	case "status":
		return cmdStatus(sisa)
	case "start", "stop", "restart", "run":
		return cmdAksi(sub, sisa)
	case "logs":
		return cmdLogs(sisa)
	case "riwayat":
		return cmdRiwayat(sisa)
	case "reload":
		return cmdReload(sisa)
	case "doctor":
		return cmdDoctor(sisa)
	case "ambil-alih":
		return cmdAmbilAlih(sisa)
	case "kembalikan":
		return cmdKembalikan(sisa)
	case "version", "-version", "--version":
		fmt.Printf("drunnerd %s\n", version)
		return exitOK
	case "help", "-h", "--help":
		usage()
		return exitOK
	default:
		fmt.Fprintf(os.Stderr, "drunnerd: subcommand tak dikenal: %q\n\n", sub)
		usage()
		return exitUsage
	}
}

func gagal(f string, a ...any) int {
	fmt.Fprintf(os.Stderr, "drunnerd %s: %s\n", subAktif, fmt.Sprintf(f, a...))
	return exitError
}

// --- flag yang dipakai bersama ---

type umum struct {
	akar       *string
	runtimeDir *string
	dirPlist   *string
	alamat     *string
}

func flagUmum(fs *flag.FlagSet) *umum {
	akarBawaan := os.Getenv("DRUNNER_ROOT")
	if akarBawaan == "" {
		if exe, err := os.Executable(); err == nil {
			if a, ok := unit.AkarRepo(filepath.Dir(exe)); ok {
				akarBawaan = a
			}
		}
	}
	if akarBawaan == "" {
		if wd, err := os.Getwd(); err == nil {
			if a, ok := unit.AkarRepo(wd); ok {
				akarBawaan = a
			}
		}
	}

	u := &umum{
		akar: fs.String("root", akarBawaan, "akar repo (tempat artisan & daemons/ berada)"),
		alamat: fs.String("addr", bawaanEnv("DRUNNER_ADDR", "127.0.0.1:3034"),
			"alamat HTTP runner"),
	}
	u.runtimeDir = fs.String("runtime-dir", os.Getenv("DRUNNER_RUNTIME_DIR"),
		"direktori state & token (bawaan: {ROOT}/storage/daemons/drunner)")
	// Ada supaya skrip pembuktian bisa menguji kaidah "jangan jalankan unit yang
	// masih dipegang launchd" tanpa menyentuh ~/Library/LaunchAgents mesin ini —
	// di sana ada plist daemon yang benar-benar hidup.
	u.dirPlist = fs.String("launch-agents-dir", os.Getenv("DRUNNER_LAUNCH_AGENTS_DIR"),
		"direktori plist launchd (bawaan: ~/Library/LaunchAgents)")
	return u
}

func (u *umum) selesaikan() (akar, runtimeDir string, err error) {
	akar = *u.akar
	if akar == "" {
		return "", "", fmt.Errorf("akar repo tak ditemukan — sebutkan dengan --root")
	}
	if a, err := filepath.Abs(akar); err == nil {
		akar = a
	}
	runtimeDir = *u.runtimeDir
	if runtimeDir == "" {
		runtimeDir = filepath.Join(akar, "storage", "daemons", "drunner")
	}
	if u.dirPlist != nil && *u.dirPlist != "" {
		awasi.DirLaunchAgents = *u.dirPlist
	}
	return akar, runtimeDir, nil
}

func bawaanEnv(kunci, bawaan string) string {
	if v := os.Getenv(kunci); v != "" {
		return v
	}
	return bawaan
}

func usage() {
	fmt.Fprint(os.Stderr, `drunnerd — runner proses DLabsOS

Pemakaian:
  drunnerd <subcommand> [flag]

Subcommand:
  serve         Jalankan runner: temukan unit, jalankan dan awasi, pindai
                manifest secara berkala, sajikan HTTP + SSE. Hanya SATU instans
                yang boleh berjalan; yang kedua keluar dengan kode 3, tidak
                menunggu.

  status        Tampilkan unit beserta keadaannya. Bekerja juga saat runner
                tidak berjalan — yang ditampilkan lalu hasil discovery saja,
                dan itu dikatakan, bukan disamarkan jadi "semua mati".

  start|stop|restart <unit>
                Ubah keadaan satu unit lewat runner yang sedang berjalan.

  run <unit>    Jalankan unit oneshot sekarang, di luar jadwalnya. Jadwal
                berikutnya TIDAK bergeser karenanya.

  logs <unit>   Tarik baris terakhir log unit.
  riwayat <unit>
                Riwayat penjalanan unit: mulai, durasi, exit code, sebab.
  reload        Temukan ulang manifest sekarang juga, tanpa menunggu pemindai
                berkala. Unit yang sidiknya tak berubah TIDAK direstart.

  doctor        Periksa manifest tanpa menjalankan apa pun: unit rusak, slug
                bentrok, requires yang menunjuk unit tak dikenal, lingkaran
                requires, serta tabrakan port dan socket.

  ambil-alih <unit>
                Pindahkan satu unit dari launchd ke runner: bootout plist
                lamanya, hapus plist-nya, lalu jalankan di sini.
  kembalikan <unit>
                Kebalikannya. Plist-nya dipulihkan dengan:
                php artisan daemon:sync --slug=<unit>

Flag umum:
  --root         akar repo (bawaan: diturunkan dari path executable)
  --runtime-dir  state & token (bawaan: {ROOT}/storage/daemons/drunner)
  --addr         alamat HTTP runner (bawaan: 127.0.0.1:3034)
  --jeda-pindai  selang pemindaian manifest (bawaan: 5s; 0 mematikannya)

Jalankan "drunnerd <subcommand> -h" untuk flag masing-masing.
`)
}
