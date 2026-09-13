package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"log"
	"os"
	"os/signal"
	"path/filepath"
	"runtime"
	"strings"
	"syscall"
	"time"

	"drunnerd/awasi"
	"drunnerd/catat"
	"drunnerd/keadaan"
	"drunnerd/sajian"
)

func cmdServe(args []string) int {
	fs := flag.NewFlagSet("serve", flag.ContinueOnError)
	u := flagUmum(fs)
	dirLog := fs.String("log-dir", "", "direktori log unit (bawaan: {ROOT}/storage/logs/drunner)")
	jedaPindai := fs.Duration("jeda-pindai", jedaPindaiBawaan(),
		"selang pemindaian manifest (0 = mati; perubahan hanya berlaku lewat reload)")
	origins := fs.String("allow-origin", "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758",
		"daftar Origin yang boleh, dipisah koma")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}

	akar, runtimeDir, err := u.selesaikan()
	if err != nil {
		return gagal("%v", err)
	}
	if *dirLog == "" {
		*dirLog = awasi.DirLogBawaan(akar)
	}

	// Dinaikkan SEBELUM unit pertama dijalankan: batas ini diwarisi anak saat
	// fork, jadi menaikkannya sesudah itu tak menolong satu pun yang sudah jalan.
	// Reporting the ceiling is half the point of raising it, so a platform without one says so
	// rather than printing "0 -> 0", which reads as a limit that was found and left alone.
	if !awasi.FileLimitApplies {
		log.Printf("batas deskriptor berkas: tak ada padanan per-proses di %s — dilewati", runtime.GOOS)
	} else if lama, baru, err := awasi.NaikkanBatasBerkas(); err != nil {
		log.Printf("PERINGATAN: batas deskriptor berkas tetap %d — %v. Daemon yang "+
			"membuka banyak koneksi sekaligus akan mati saat menyala, dan yang "+
			"terbaca cuma `crashloop`", lama, err)
	} else {
		log.Printf("batas deskriptor berkas: %d -> %d (diwarisi seluruh unit)", lama, baru)
	}

	store, err := keadaan.Buka(runtimeDir)
	if err != nil {
		return gagal("%v", err)
	}
	defer store.Close()

	// Kunci diambil SEBELUM listener dibuka dan sebelum satu unit pun
	// disentuh: dua runner yang sama-sama merasa berhak akan men-spawn
	// salinan kedua tiap daemon.
	kunci, err := keadaan.Ambil(store)
	if err != nil {
		if errors.Is(err, keadaan.ErrTerkunci) {
			fmt.Fprintf(os.Stderr, "drunnerd serve: %v\n", err)
			return exitKunciAda
		}
		return gagal("%v", err)
	}
	defer kunci.Lepas()

	token, err := sajian.MuatAtauBuatToken(filepath.Join(runtimeDir, "token"))
	if err != nil {
		return gagal("%v", err)
	}

	ctx, batal := signal.NotifyContext(context.Background(), syscall.SIGTERM, syscall.SIGINT)
	defer batal()

	siaran := catat.NewSiaran()
	runner := awasi.NewRunner(ctx, akar, *dirLog, store, siaran)

	if err := runner.Muat(ctx); err != nil {
		return gagal("%v", err)
	}

	diadopsi, dilupakan := runner.AdopsiYangTersisa()
	if len(diadopsi) > 0 {
		log.Printf("proses diadopsi kembali: %s", strings.Join(diadopsi, ", "))
	}
	if len(dilupakan) > 0 {
		// Dilaporkan, tidak didiamkan: catatan yang dibuang berarti runner
		// kehilangan jejak sesuatu, dan itu harus bisa dibaca sesudahnya.
		log.Printf("catatan proses dibuang (tak lolos verifikasi, prosesnya TIDAK disentuh): %s",
			strings.Join(dilupakan, ", "))
	}

	for _, r := range runner.Temuan().Rusak() {
		log.Printf("PERINGATAN: unit %s tidak dijalankan — %s", r.Slug, r.Rusak)
	}

	runner.MulaiSemua(ctx)

	var jalan, diamati int
	for _, r := range runner.Semua() {
		switch r.Status {
		case awasi.Diamati:
			diamati++
		case awasi.Jalan, awasi.Bangun:
			jalan++
		}
	}
	log.Printf("drunnerd %s siap di %s — %d unit jalan, %d ditahan",
		version, *u.alamat, jalan, diamati)

	go runner.Pindai(ctx, *jedaPindai)
	go runner.Penjadwal().Jalan(ctx)

	srv := sajian.New(ctx, runner, token, strings.Split(*origins, ","))
	errSajian := make(chan error, 1)
	go func() { errSajian <- sajian.Layani(ctx, *u.alamat, srv.Handler()) }()

	select {
	case <-ctx.Done():
	case err := <-errSajian:
		if err != nil {
			batal()
			runner.HentikanSemua()
			return gagal("%v", err)
		}
	}

	log.Printf("drunnerd berhenti — menghentikan unit dalam urutan terbalik")
	runner.HentikanSemua()
	if n, err := store.PangkasRiwayat(200); err == nil && n > 0 {
		log.Printf("riwayat dipangkas: %d baris dibuang", n)
	}
	return exitOK
}

// jedaPindaiBawaan memberi jalan keluar lewat environment untuk mesin yang
// direktori repo-nya mahal dibaca (mount jaringan), tanpa menuntut plist
// diubah.
func jedaPindaiBawaan() time.Duration {
	if v := os.Getenv("DRUNNER_JEDA_PINDAI"); v != "" {
		if d, err := time.ParseDuration(v); err == nil {
			return d
		}
		log.Printf("PERINGATAN: DRUNNER_JEDA_PINDAI=%q bukan durasi yang sah — memakai bawaan", v)
	}
	return 5 * time.Second
}
