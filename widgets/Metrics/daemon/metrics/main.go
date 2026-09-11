package main

import (
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"log"
	"net"
	"net/http"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"github.com/shirou/gopsutil/v3/cpu"
)

func main() {
	addr := flag.String("addr", "127.0.0.1:3030", "listen address")
	interval := flag.Duration("interval", time.Second, "sampling interval (live stream)")
	idleInterval := flag.Duration("idle-interval", 60*time.Second, "sampling interval saat tak ada subscriber (hemat daya)")
	histSize := flag.Int("history", 120, "in-memory ring buffer size")
	mountpoint := flag.String("mount", "/", "filesystem mountpoint to monitor")
	dbPath := flag.String("db", "storage/metrics.sqlite", "sqlite path for persistence")
	persistEvery := flag.Duration("persist-interval", 15*time.Second, "DB write cadence")
	retention := flag.Duration("retention", 168*time.Hour, "data retention window")
	allowOrigin := flag.String("allow-origin", "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758", "comma-separated CORS origins yang diizinkan (workspace)")
	flag.Parse()

	// Allowlist origin: metricsd bind 127.0.0.1 tapi diakses cross-origin oleh
	// browser dari halaman workspace. Sebelumnya "*" — artinya situs web APA PUN
	// yang dibuka user bisa fetch CPU/RAM/disk host. Batasi ke origin workspace.
	for _, o := range strings.Split(*allowOrigin, ",") {
		if o = strings.TrimSpace(o); o != "" {
			allowedOrigins[o] = true
		}
	}

	store, err := NewStore(*dbPath, *retention)
	if err != nil {
		log.Fatalf("metricsd: open store: %v", err)
	}
	defer store.Close()

	coll := NewCollector(*mountpoint, *histSize)

	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()

	go coll.Run(ctx, *interval, *idleInterval, *persistEvery, func(s Sample) {
		if err := store.Insert(s); err != nil {
			log.Printf("metricsd: persist: %v", err)
		}
	})
	go store.RunRetention(ctx, time.Hour)

	mux := http.NewServeMux()
	mux.HandleFunc("/snapshot", withCORS(handleMetrics(coll)))
	mux.HandleFunc("/history", withCORS(handleHistory(coll, store)))
	mux.HandleFunc("/stream", withCORS(handleStream(coll)))
	mux.HandleFunc("/info", withCORS(handleInfo()))
	mux.HandleFunc("/healthz", withCORS(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusOK)
		fmt.Fprintln(w, "ok")
	}))

	// Fail-loud kalau port sudah dipakai (listen eksplisit sebelum Serve).
	ln, err := net.Listen("tcp", *addr)
	if err != nil {
		log.Fatalf("metricsd: cannot listen on %s: %v", *addr, err)
	}

	// ReadHeaderTimeout membatasi waktu baca header request (mitigasi slowloris).
	// WriteTimeout SENGAJA tidak di-set (0) — /stream adalah SSE long-lived; timeout
	// tulis akan memutus stream metrik.
	srv := &http.Server{Handler: mux, ReadHeaderTimeout: 5 * time.Second}

	go func() {
		<-ctx.Done()
		shutCtx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		_ = srv.Shutdown(shutCtx)
	}()

	log.Printf("metricsd: listening on %s (interval=%s idle=%s persist=%s retention=%s mount=%s)",
		*addr, *interval, *idleInterval, *persistEvery, *retention, *mountpoint)

	if err := srv.Serve(ln); err != nil && err != http.ErrServerClosed {
		log.Fatalf("metricsd: serve: %v", err)
	}
	log.Println("metricsd: stopped")
}

// allowedOrigins diisi dari flag -allow-origin saat startup (origin workspace).
var allowedOrigins = map[string]bool{}

// withCORS me-reflect Origin request hanya bila ada di allowlist workspace.
// Origin lain (situs web sembarang) tidak mendapat header CORS → browser blokir
// pembacaan response, jadi metrik host tak bocor ke halaman pihak ketiga.
func withCORS(h http.HandlerFunc) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if origin := r.Header.Get("Origin"); origin != "" && allowedOrigins[origin] {
			w.Header().Set("Access-Control-Allow-Origin", origin)
			w.Header().Set("Vary", "Origin")
			w.Header().Set("Access-Control-Allow-Methods", "GET, OPTIONS")
		}
		if r.Method == http.MethodOptions {
			w.WriteHeader(http.StatusNoContent)
			return
		}
		h(w, r)
	}
}

// HostInfo adalah metadata statis (bukan sample per-detik) — model CPU dan
// jumlah core, dibaca sekali dan di-cache untuk umur proses daemon.
type HostInfo struct {
	Model string `json:"model"`
	Cores int    `json:"cores"`
}

func handleInfo() http.HandlerFunc {
	info := HostInfo{Model: "Unknown CPU", Cores: 0}
	if infos, err := cpu.Info(); err == nil && len(infos) > 0 {
		info.Model = infos[0].ModelName
	}
	if n, err := cpu.Counts(true); err == nil {
		info.Cores = n
	}
	return func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, info)
	}
}

func handleMetrics(c *Collector) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		s, ok := c.Latest()
		if !ok {
			http.Error(w, `{"error":"no data yet"}`, http.StatusServiceUnavailable)
			return
		}
		writeJSON(w, s)
	}
}

func handleHistory(c *Collector, store *Store) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		q := r.URL.Query()

		// Tanpa range → ring buffer in-memory (live, resolusi penuh).
		if q.Get("range") == "" {
			writeJSON(w, c.History())
			return
		}

		// Dengan range → query dari SQLite + downsample per step.
		rng, err := time.ParseDuration(q.Get("range"))
		if err != nil {
			http.Error(w, `{"error":"bad range"}`, http.StatusBadRequest)
			return
		}
		step := time.Minute
		if v := q.Get("step"); v != "" {
			if st, err := time.ParseDuration(v); err == nil {
				step = st
			}
		}
		data, err := store.Query(rng, step)
		if err != nil {
			http.Error(w, `{"error":"query failed"}`, http.StatusInternalServerError)
			return
		}
		writeJSON(w, data)
	}
}

func handleStream(c *Collector) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		fl, ok := w.(http.Flusher)
		if !ok {
			http.Error(w, "streaming unsupported", http.StatusInternalServerError)
			return
		}
		w.Header().Set("Content-Type", "text/event-stream")
		w.Header().Set("Cache-Control", "no-cache")
		w.Header().Set("Connection", "keep-alive")

		ch := c.Subscribe()
		defer c.Unsubscribe(ch)

		// Kirim snapshot terkini segera supaya klien tidak menunggu tick pertama.
		if s, ok := c.Latest(); ok {
			writeSSE(w, s)
			fl.Flush()
		}

		for {
			select {
			case <-r.Context().Done():
				return
			case s, ok := <-ch:
				if !ok {
					return
				}
				writeSSE(w, s)
				fl.Flush()
			}
		}
	}
}

func writeJSON(w http.ResponseWriter, v any) {
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(v)
}

func writeSSE(w http.ResponseWriter, s Sample) {
	b, _ := json.Marshal(s)
	fmt.Fprintf(w, "data: %s\n\n", b)
}
