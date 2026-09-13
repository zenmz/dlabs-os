// Package sajian menyajikan keadaan runner lewat HTTP dan SSE.
//
// Polanya menyalin daemon lain di repo ini: token dibaca dari header ATAU
// query (EventSource tak bisa mengirim header kustom), dibandingkan
// constant-time, dan origin asing DITOLAK dengan sebabnya — bukan didiamkan
// sampai browser memunculkan galat CORS generik yang mengirim orang mencari
// kesalahan di tempat yang salah.
package api

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net"
	"net/http"
	"os"
	"strconv"
	"strings"
	"time"

	"drunnerd/supervise"
)

type Server struct {
	runner *supervise.Runner
	token  string
	origin map[string]bool

	// induk berumur sepanjang runner, bukan sepanjang satu request.
	//
	// reload dan start memicu build yang bisa berjalan menit-menitan (venv
	// Python, cargo). Diberi context request, build itu dibatalkan begitu
	// kliennya berhenti menunggu — dan `daemon:sync` memang punya timeout
	// pendek. Yang tersisa: artefak setengah jadi, atau artefak lama yang tetap
	// dijalankan seolah build-nya berhasil.
	induk context.Context
}

func New(induk context.Context, r *supervise.Runner, token string, origins []string) *Server {
	set := map[string]bool{}
	for _, o := range origins {
		if o = strings.TrimSpace(o); o != "" {
			set[o] = true
		}
	}
	return &Server{runner: r, token: token, origin: set, induk: induk}
}

func LoadOrCreateToken(path string) (string, error) {
	if b, err := os.ReadFile(path); err == nil && len(b) >= 32 {
		return strings.TrimSpace(string(b)), nil
	}
	var raw [32]byte
	if _, err := rand.Read(raw[:]); err != nil {
		return "", fmt.Errorf("bangkitkan token: %w", err)
	}
	tok := hex.EncodeToString(raw[:])
	if err := os.WriteFile(path, []byte(tok), 0o600); err != nil {
		return "", fmt.Errorf("tulis token: %w", err)
	}
	if err := lockSecretFile(path); err != nil {
		return "", fmt.Errorf("kunci izin token: %w", err)
	}
	return tok, nil
}

func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()

	// healthz sengaja tanpa token: yang menanyakannya adalah pemeriksa luar
	// yang belum tentu punya kredensial, dan jawabannya tak membocorkan apa pun.
	mux.HandleFunc("GET /healthz", s.healthz)

	mux.Handle("GET /units", s.guarded(s.unitList))
	mux.Handle("GET /units/{slug}", s.guarded(s.oneUnit))
	mux.Handle("GET /units/{slug}/logs", s.guarded(s.unitLog))
	mux.Handle("GET /units/{slug}/riwayat", s.guarded(s.unitHistory))
	mux.Handle("POST /units/{slug}/{aksi}", s.guarded(s.unitAction))
	mux.Handle("GET /stream", s.guarded(s.stream))
	mux.Handle("POST /reload", s.guarded(s.reload))
	mux.HandleFunc("OPTIONS /", func(w http.ResponseWriter, r *http.Request) {
		s.writeCORS(w, r)
		w.WriteHeader(http.StatusNoContent)
	})

	return s.corsFor(mux)
}

func (s *Server) guarded(h http.HandlerFunc) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		diberi := r.Header.Get("X-Drunner-Token")
		if diberi == "" {
			diberi = strings.TrimPrefix(r.Header.Get("Authorization"), "Bearer ")
		}
		if diberi == "" {
			diberi = r.URL.Query().Get("token")
		}
		if subtle.ConstantTimeCompare([]byte(diberi), []byte(s.token)) != 1 {
			http.Error(w, "token salah", http.StatusUnauthorized)
			return
		}
		h(w, r)
	})
}

func (s *Server) corsFor(h http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if asal := r.Header.Get("Origin"); asal != "" && !s.origin[asal] {
			http.Error(w, "Origin "+asal+" tak ada di --allow-origin", http.StatusForbidden)
			return
		}
		s.writeCORS(w, r)
		h.ServeHTTP(w, r)
	})
}

func (s *Server) writeCORS(w http.ResponseWriter, r *http.Request) {
	asal := r.Header.Get("Origin")
	if asal == "" || !s.origin[asal] {
		return
	}
	w.Header().Set("Access-Control-Allow-Origin", asal)
	w.Header().Set("Vary", "Origin")
	w.Header().Set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
	w.Header().Set("Access-Control-Allow-Headers", "Content-Type, X-Drunner-Token, Authorization")
}

func (s *Server) healthz(w http.ResponseWriter, r *http.Request) {
	sendJSON(w, http.StatusOK, map[string]any{"status": "ok", "unit": len(s.runner.All())})
}

func (s *Server) unitList(w http.ResponseWriter, r *http.Request) {
	sendJSON(w, http.StatusOK, map[string]any{
		"unit": s.runner.All(),
		// Dependensi yang menunjuk unit tak dikenal ikut dilaporkan: diabaikan
		// diam-diam, ia terbaca sebagai urutan yang sudah dijamin.
		"requires_hilang": s.runner.Missing(),
	})
}

func (s *Server) oneUnit(w http.ResponseWriter, r *http.Request) {
	slug := r.PathValue("slug")
	p, ada := s.runner.Watcher(slug)
	if !ada {
		http.Error(w, "unit tak dikenal", http.StatusNotFound)
		return
	}
	sendJSON(w, http.StatusOK, p.Summary())
}

func (s *Server) unitLog(w http.ResponseWriter, r *http.Request) {
	slug := r.PathValue("slug")
	l, ada := s.runner.UnitLogs(slug)
	if !ada {
		http.Error(w, "unit tak dikenal", http.StatusNotFound)
		return
	}
	n, _ := strconv.Atoi(r.URL.Query().Get("tail"))
	if n <= 0 {
		n = 200
	}
	sendJSON(w, http.StatusOK, map[string]any{"slug": slug, "baris": l.Last(n)})
}

func (s *Server) unitHistory(w http.ResponseWriter, r *http.Request) {
	slug := r.PathValue("slug")
	if _, ada := s.runner.Watcher(slug); !ada {
		http.Error(w, "unit tak dikenal: "+slug, http.StatusNotFound)
		return
	}
	n := 20
	if v := r.URL.Query().Get("n"); v != "" {
		if k, err := strconv.Atoi(v); err == nil && k > 0 {
			n = k
		}
	}
	daftar, err := s.runner.History(slug, n)
	if err != nil {
		http.Error(w, err.Error(), http.StatusInternalServerError)
		return
	}
	sendJSON(w, http.StatusOK, map[string]any{"slug": slug, "riwayat": daftar})
}

func (s *Server) unitAction(w http.ResponseWriter, r *http.Request) {
	slug, aksi := r.PathValue("slug"), r.PathValue("aksi")
	var err error
	switch aksi {
	case "start":
		err = s.runner.Start(s.induk, slug)
	case "stop":
		err = s.runner.Stop(slug)
	case "restart":
		err = s.runner.Restart(s.induk, slug)
	case "run":
		err = s.runner.Spawn(slug)
	default:
		http.Error(w, "aksi tak dikenal: "+aksi, http.StatusBadRequest)
		return
	}
	if err != nil {
		http.Error(w, err.Error(), http.StatusBadRequest)
		return
	}
	p, _ := s.runner.Watcher(slug)
	sendJSON(w, http.StatusOK, p.Summary())
}

func (s *Server) reload(w http.ResponseWriter, r *http.Request) {
	if err := s.runner.Load(s.induk); err != nil {
		http.Error(w, err.Error(), http.StatusInternalServerError)
		return
	}
	sendJSON(w, http.StatusOK, map[string]any{"unit": s.runner.All()})
}

func (s *Server) stream(w http.ResponseWriter, r *http.Request) {
	fl, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "streaming tak didukung", http.StatusInternalServerError)
		return
	}
	w.Header().Set("Content-Type", "text/event-stream")
	w.Header().Set("Cache-Control", "no-cache")
	w.Header().Set("Connection", "keep-alive")

	ch, lepas := s.runner.Broadcast().Subscribe()
	defer lepas()

	// Keadaan awal dikirim segera supaya panel tak menunggu baris pertama.
	writeEvent(w, "keadaan", s.runner.All())
	fl.Flush()

	detak := time.NewTicker(20 * time.Second)
	defer detak.Stop()

	for {
		select {
		case <-r.Context().Done():
			return
		case b, ok := <-ch:
			if !ok {
				// Penonton yang tertinggal diputus, dan diberi tahu SEBABNYA.
				// Pemutusan senyap terbaca seperti daemon yang mati.
				writeEvent(w, "putus", map[string]string{
					"sebab": "viewer tertinggal — sambung ulang lalu tarik riwayat lewat /units/{slug}/logs",
				})
				fl.Flush()
				return
			}
			writeEvent(w, "log", b)
			fl.Flush()
		case <-detak.C:
			writeEvent(w, "keadaan", s.runner.All())
			fl.Flush()
		}
	}
}

func writeEvent(w http.ResponseWriter, jenis string, isi any) {
	b, err := json.Marshal(isi)
	if err != nil {
		return
	}
	fmt.Fprintf(w, "event: %s\ndata: %s\n\n", jenis, b)
}

func sendJSON(w http.ResponseWriter, kode int, isi any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(kode)
	_ = json.NewEncoder(w).Encode(isi)
}

// Serve membuka listener SECARA EKSPLISIT sebelum melayani, supaya "port sudah
// dipakai" jadi galat yang dikembalikan — bukan baris log setengah detik
// kemudian yang gampang terlewat.
func Serve(ctx context.Context, alamat string, h http.Handler) error {
	ln, err := net.Listen("tcp", alamat)
	if err != nil {
		return fmt.Errorf("bind %s: %w", alamat, err)
	}

	srv := &http.Server{
		Handler:           h,
		ReadHeaderTimeout: 5 * time.Second,
		// WriteTimeout SENGAJA tidak diset: /stream adalah SSE yang panjang umur.
	}

	go func() {
		<-ctx.Done()
		tenggat, batal := context.WithTimeout(context.Background(), 5*time.Second)
		defer batal()
		_ = srv.Shutdown(tenggat)
	}()

	if err := srv.Serve(ln); err != nil && err != http.ErrServerClosed {
		return err
	}
	return nil
}
