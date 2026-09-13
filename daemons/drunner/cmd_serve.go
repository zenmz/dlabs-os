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

	"drunnerd/api"
	"drunnerd/logbook"
	"drunnerd/state"
	"drunnerd/supervise"
)

func cmdServe(args []string) int {
	fs := flag.NewFlagSet("serve", flag.ContinueOnError)
	u := commonFlags(fs)
	dirLog := fs.String("log-dir", "", "direktori log unit (bawaan: {ROOT}/storage/logs/drunner)")
	jedaPindai := fs.Duration("jeda-pindai", defaultScanInterval(),
		"selang pemindaian manifest (0 = mati; perubahan hanya berlaku lewat reload)")
	origins := fs.String("allow-origin", "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758",
		"daftar Origin yang boleh, dipisah koma")
	if err := fs.Parse(args); err != nil {
		return exitUsage
	}

	akar, runtimeDir, err := u.resolve()
	if err != nil {
		return failed("%v", err)
	}
	if *dirLog == "" {
		*dirLog = supervise.DefaultLogDir(akar)
	}

	// Raised BEFORE the first unit starts: this limit is inherited by children at fork, so
	// raising it afterwards helps none of the ones already running.
	// Reporting the ceiling is half the point of raising it, so a platform without one says so
	// rather than printing "0 -> 0", which reads as a limit that was found and left alone.
	if !supervise.FileLimitApplies {
		log.Printf("batas deskriptor berkas: tak ada padanan per-proses di %s — dilewati", runtime.GOOS)
	} else if lama, baru, err := supervise.RaiseFileLimit(); err != nil {
		log.Printf("PERINGATAN: batas deskriptor berkas tetap %d — %v. Daemon yang "+
			"membuka banyak koneksi sekaligus akan mati saat menyala, dan yang "+
			"terbaca cuma `crashloop`", lama, err)
	} else {
		log.Printf("batas deskriptor berkas: %d -> %d (diwarisi seluruh unit)", lama, baru)
	}

	store, err := state.Open(runtimeDir)
	if err != nil {
		return failed("%v", err)
	}
	defer store.Close()

	// The lock is taken BEFORE the listener opens and before a single unit is touched: two
	// runners that both believe they are entitled will spawn a second copy of every daemon.
	kunci, err := state.Get(store)
	if err != nil {
		if errors.Is(err, state.ErrLocked) {
			fmt.Fprintf(os.Stderr, "drunnerd serve: %v\n", err)
			return exitKunciAda
		}
		return failed("%v", err)
	}
	defer kunci.Release()

	token, err := api.LoadOrCreateToken(filepath.Join(runtimeDir, "token"))
	if err != nil {
		return failed("%v", err)
	}

	ctx, batal := signal.NotifyContext(context.Background(), syscall.SIGTERM, syscall.SIGINT)
	defer batal()

	siaran := logbook.NewBroadcast()
	runner := supervise.NewRunner(ctx, akar, *dirLog, store, siaran)

	if err := runner.Load(ctx); err != nil {
		return failed("%v", err)
	}

	diadopsi, dilupakan := runner.RemainingAdoptions()
	if len(diadopsi) > 0 {
		log.Printf("proses diadopsi kembali: %s", strings.Join(diadopsi, ", "))
	}
	if len(dilupakan) > 0 {
		// Reported, not swallowed: a discarded record means the runner lost track of
		// something, and that has to be readable afterwards.
		log.Printf("catatan proses dibuang (tak lolos verifikasi, prosesnya TIDAK disentuh): %s",
			strings.Join(dilupakan, ", "))
	}

	for _, r := range runner.Found().Broken() {
		log.Printf("PERINGATAN: unit %s tidak dijalankan — %s", r.Slug, r.Broken)
	}

	runner.StartAll(ctx)

	var running, diamati int
	for _, r := range runner.All() {
		switch r.Status {
		case supervise.Diamati:
			diamati++
		case supervise.Running, supervise.Build:
			running++
		}
	}
	log.Printf("drunnerd %s siap di %s — %d unit running, %d ditahan",
		version, *u.alamat, running, diamati)

	go runner.Scan(ctx, *jedaPindai)
	go runner.Scheduler().Running(ctx)

	srv := api.New(ctx, runner, token, strings.Split(*origins, ","))
	errSajian := make(chan error, 1)
	go func() { errSajian <- api.Serve(ctx, *u.alamat, srv.Handler()) }()

	select {
	case <-ctx.Done():
	case err := <-errSajian:
		if err != nil {
			batal()
			runner.StopAll()
			return failed("%v", err)
		}
	}

	log.Printf("drunnerd berhenti — menghentikan unit dalam urutan terbalik")
	runner.StopAll()
	if n, err := store.PruneHistory(200); err == nil && n > 0 {
		log.Printf("riwayat dipangkas: %d baris dibuang", n)
	}
	return exitOK
}

// defaultScanInterval offers a way out through the environment for machines whose repo
// directory is expensive to read (a network mount), without demanding the plist be edited.
func defaultScanInterval() time.Duration {
	if v := os.Getenv("DRUNNER_JEDA_PINDAI"); v != "" {
		if d, err := time.ParseDuration(v); err == nil {
			return d
		}
		log.Printf("PERINGATAN: DRUNNER_JEDA_PINDAI=%q bukan durasi yang sah — memakai bawaan", v)
	}
	return 5 * time.Second
}
