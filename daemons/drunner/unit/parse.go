package unit

import (
	"drunnerd/jadwal"

	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"math"
	"path/filepath"
	"sort"
	"strconv"
	"strings"
	"syscall"
	"time"
)

// Bawaan disamakan dengan perilaku plist launchd hari ini supaya migrasi tidak
// mengubah perilaku diam-diam:
//
//	restart on-failure  ≡ KeepAlive{Crashed:true, SuccessfulExit:false}
//	stop TERM lalu KILL ≡ yang dilakukan launchd saat bootout
//
// Satu hal yang SENGAJA berbeda dan harus disadari: launchd memakai
// ThrottleInterval 5 detik yang datar dan mencoba selamanya. Di sini jedanya
// eksponensial 1s→60s DAN ada batas crash-loop, jadi unit yang rusak permanen
// berhenti dicoba alih-alih merestart tanpa henti dalam senyap.
const (
	BawaanBackoffMin    = 1 * time.Second
	BawaanBackoffMax    = 60 * time.Second
	BawaanBackoffFaktor = 2.0

	BawaanCrashRestart = 5
	BawaanCrashJendela = 60 * time.Second

	BawaanTenggatStop = 10 * time.Second

	BawaanSehatInterval = 15 * time.Second
	BawaanSehatTenggat  = 5 * time.Second
	BawaanSehatTenggang = 20 * time.Second

	// Satu probe meleset bukan bukti daemon buntu: ia juga bentuk yang diambil
	// mesin yang baru bangun tidur, koneksi pool yang jadi bangkai, dan proses
	// yang menyalip bind port sesudah restart. Membunuh unit atas satu probe
	// berarti daemon sehat mati tiap kali laptop ditutup.
	BawaanSehatAmbang = 3

	BawaanLogUkuran int64 = 10 << 20
	BawaanLogSimpan       = 3
)

// DariManifest menerjemahkan satu berkas manifest jadi nol atau lebih unit.
//
// Manifest yang tak bisa diurai TIDAK dilewati diam-diam — ia menghasilkan satu
// unit bertanda rusak yang tetap muncul di daftar. Di PHP, manifest rusak
// membuat daemonnya lenyap dari discovery, lalu plist-nya disapu sebagai yatim
// pada sync berikutnya: satu koma yang salah ketik membongkar daemon yang
// sehat, tanpa satu pun pesan.
func DariManifest(akar, pathManifest string, asal Asal, isi []byte) []Unit {
	folder := NamaCadangan(pathManifest, asal)

	var m map[string]any
	if err := json.Unmarshal(isi, &m); err != nil {
		return []Unit{{
			Slug:         folder,
			Asal:         asal,
			PathManifest: pathManifest,
			Rusak:        fmt.Sprintf("manifest tak bisa diurai: %v", err),
		}}
	}

	var hasil []Unit

	if blok, ada := petaDari(m["daemon"]); ada {
		// Slug blok tunggal datang dari manifest.slug, BUKAN daemon.name.
		// `plugins/DMigrasi/daemon/dmigrasi/manifest.json` bernama "dmigrasid" tapi berslug
		// "dmigrasi", dan seluruh artefak di mesin ini (plist, runtime dir)
		// memakai slug itu.
		slug := teksDari(m["slug"])
		if slug == "" {
			slug = folder
		}
		hasil = append(hasil, dariBlok(akar, slug, asal, pathManifest, blok))
	} else if m["daemon"] != nil {
		hasil = append(hasil, Unit{
			Slug: folder, Asal: asal, PathManifest: pathManifest,
			Rusak: "field \"daemon\" ada tapi bukan objek",
		})
	}

	daftar, _ := m["daemons"].([]any)
	for i, e := range daftar {
		blok, ok := petaDari(e)
		if !ok {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Asal: asal, PathManifest: pathManifest,
				Rusak: "entri \"daemons\" bukan objek",
			})
			continue
		}
		// Entri array berslug dari `name`-nya sendiri, bukan dari slug paket.
		nama := teksDari(blok["name"])
		if nama == "" {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Asal: asal, PathManifest: pathManifest,
				Rusak: "entri \"daemons\" tanpa field \"name\" — namanya adalah slug-nya",
			})
			continue
		}
		hasil = append(hasil, dariBlok(akar, nama, asal, pathManifest, blok))
	}

	return hasil
}

// NamaCadangan adalah slug yang dipakai kalau manifest tak menyebutkan slug-nya
// sendiri — termasuk saat manifestnya rusak dan tak ada yang bisa dibaca darinya.
//
// Untuk manifest paket, itu nama folder induk (persis seperti PHP). Untuk dropin
// di units.d, folder induknya SELALU "units.d", jadi memakainya membuat setiap
// dropin rusak bernama sama — dan dua di antaranya akan dilaporkan sebagai
// bentrokan slug yang tak pernah ada.
func NamaCadangan(pathManifest string, asal Asal) string {
	if asal == AsalRepo || asal == AsalRuntime {
		nama := filepath.Base(pathManifest)
		return strings.TrimSuffix(nama, filepath.Ext(nama))
	}
	return filepath.Base(filepath.Dir(pathManifest))
}

func dariBlok(akar, slug string, asal Asal, pathManifest string, b map[string]any) Unit {
	tok := Token(akar, pathManifest, slug)

	u := Unit{
		Slug:         slug,
		Asal:         asal,
		PathManifest: pathManifest,
		Nama:         teksDari(b["name"]),
		Runtime:      teksDari(b["runtime"]),
		Tipe:         TipeService,
		Aktif:        true,
		Restart:      RestartSaatGagal,
		Backoff:      Backoff{Min: BawaanBackoffMin, Max: BawaanBackoffMax, Faktor: BawaanBackoffFaktor},
		CrashLoop:    CrashLoop{Restart: BawaanCrashRestart, Jendela: BawaanCrashJendela},
		SinyalStop:   syscall.SIGTERM,
		TenggatStop:  BawaanTenggatStop,
		Log:          Log{UkuranMaks: BawaanLogUkuran, Simpan: BawaanLogSimpan},
		Env:          map[string]string{},
	}

	var salah []string
	tolak := func(f string, a ...any) { salah = append(salah, fmt.Sprintf(f, a...)) }

	// --- port & socket dibaca LEBIH DULU: keduanya jadi token bagi field lain ---
	//
	// Urutannya mengikat. Dibaca sesudah program/health, {PORT} dan {SOCKET} di
	// sana tak akan pernah tergantikan dan argv-nya berangkat apa adanya — sebuah
	// daemon yang gagal menyala dengan argumen yang tak masuk akal.
	bacaCacah(b, "port", 1, &u.Port, tolak)
	if u.Port > 65535 {
		tolak("port %d di luar jangkauan (1-65535)", u.Port)
		u.Port = 0
	}
	if u.Port > 0 {
		tok["{PORT}"] = strconv.Itoa(u.Port)
	}
	if s := teksDari(b["socket"]); s != "" {
		u.Socket = ganti(s, tok)
		tok["{SOCKET}"] = u.Socket
	}

	// --- field yang disubstitusi token (lima, persis seperti PHP) ---

	for _, c := range daftarTeks(b["build"]) {
		u.Build = append(u.Build, ganti(c, tok))
	}
	if s := teksDari(b["ready"]); s != "" {
		u.Ready = ganti(s, tok)
	}
	for _, a := range daftarTeks(b["program"]) {
		u.Program = append(u.Program, ganti(a, tok))
	}
	if s := teksDari(b["cwd"]); s != "" {
		u.Cwd = ganti(s, tok)
	} else if asal == AsalRepo || asal == AsalRuntime {
		// Dropin units.d menjalankan perintah yang sudah terpasang di mesin
		// (php artisan queue:work, reverb) dan tak punya daemons/{slug}/.
		// Membawakan cwd ke sana berarti spawn yang gagal chdir — proses yang
		// tak pernah menyala, dengan galat yang menyebut folder yang memang tak
		// seharusnya ada.
		u.Cwd = akar
	} else {
		// Untuk unit paket, bawaannya HARUS source daemonnya: itu yang dipakai
		// DaemonManager PHP, dan kesetaraan keduanya ditegakkan
		// fixture/setara-plist-proof.sh.
		u.Cwd = SumberDaemon(akar, pathManifest, slug)
	}
	u.Env["PATH"] = PathRuntime
	if env, ok := petaDari(b["env"]); ok {
		for k, v := range env {
			// Key TIDAK disubstitusi — hanya value. Sama seperti PHP.
			u.Env[k] = ganti(teksDari(v), tok)
		}
	}

	if len(u.Program) == 0 {
		tolak("field \"program\" kosong — tak ada yang bisa dijalankan")
	}

	// --- field baru DRunner ---

	if s := teksDari(b["type"]); s != "" {
		switch Tipe(s) {
		case TipeService, TipeOneshot:
			u.Tipe = Tipe(s)
		default:
			tolak("type %q tak dikenal (service|oneshot)", s)
		}
	}
	if v, ada := b["enabled"]; ada {
		bo, ok := v.(bool)
		if !ok {
			tolak("enabled harus true/false")
		} else {
			u.Aktif = bo
		}
	}
	if s := teksDari(b["restart"]); s != "" {
		switch Restart(s) {
		case RestartSelalu, RestartSaatGagal, RestartTidak:
			u.Restart = Restart(s)
		default:
			tolak("restart %q tak dikenal (always|on-failure|never)", s)
		}
	}
	if bo, ok := petaDari(b["backoff"]); ok {
		bacaDurasi(bo, "min", &u.Backoff.Min, tolak)
		bacaDurasi(bo, "max", &u.Backoff.Max, tolak)
		if v, ada := bo["factor"]; ada {
			f, ok := angkaDari(v)
			switch {
			case !ok:
				tolak("backoff.factor bukan angka")
			case f < 1:
				tolak("backoff.factor %v < 1 — jeda yang MENGECIL tiap percobaan membuat unit rusak dicoba makin cepat", f)
			default:
				u.Backoff.Faktor = f
			}
		}
	}
	if cl, ok := petaDari(b["crashloop"]); ok {
		if v, ada := cl["restarts"]; ada {
			n, ok := angkaDari(v)
			if !ok || n < 1 {
				tolak("crashloop.restarts harus angka >= 1")
			} else {
				u.CrashLoop.Restart = int(n)
			}
		}
		bacaDurasi(cl, "window", &u.CrashLoop.Jendela, tolak)
	}
	for _, r := range daftarTeks(b["requires"]) {
		if r == slug {
			tolak("requires memuat dirinya sendiri")
			continue
		}
		u.Butuh = append(u.Butuh, r)
	}
	if s := teksDari(b["stop_signal"]); s != "" {
		sig, ok := sinyal(s)
		if !ok {
			tolak("stop_signal %q tak dikenal", s)
		} else {
			u.SinyalStop = sig
		}
	}
	bacaDurasi(b, "stop_timeout", &u.TenggatStop, tolak)

	if lg, ok := petaDari(b["log"]); ok {
		if v, ada := lg["max_size"]; ada {
			n, err := ukuran(v)
			if err != nil {
				tolak("log.max_size: %v", err)
			} else {
				u.Log.UkuranMaks = n
			}
		}
		if v, ada := lg["keep"]; ada {
			n, ok := angkaDari(v)
			if !ok || n < 0 {
				tolak("log.keep harus angka >= 0")
			} else {
				u.Log.Simpan = int(n)
			}
		}
	}

	u.Sehat = bacaSehat(b["health"], tok, tolak)

	if j, ok := petaDari(b["schedule"]); ok {
		if u.Tipe != TipeOneshot {
			tolak("schedule hanya berlaku untuk type: oneshot")
		} else if terurai, err := jadwal.Urai(j); err != nil {
			tolak("%s", err)
		} else {
			u.Jadwal = &terurai
		}
	}
	if u.Tipe == TipeOneshot && u.Jadwal == nil {
		tolak("type: oneshot tanpa schedule yang sah — tak ada yang akan menjalankannya")
	}

	if len(salah) > 0 {
		u.Rusak = strings.Join(salah, "; ")
	}
	return u
}

// bacaSehat menerima DUA bentuk: string URL (bentuk yang sudah dipakai enam
// manifest hari ini) dan objek. Bentuk lama tak pernah dibaca siapa pun sampai
// sekarang, jadi menerjemahkannya jadi health check http adalah pengaktifan —
// dan itu disengaja: field yang ditulis orang tapi tak dikonsumsi siapa pun
// adalah janji yang tak pernah ditepati.
func bacaSehat(v any, tok map[string]string, tolak func(string, ...any)) *Sehat {
	if v == nil {
		return nil
	}

	s := &Sehat{
		Interval:  BawaanSehatInterval,
		Tenggat:   BawaanSehatTenggat,
		Tenggang:  BawaanSehatTenggang,
		SaatGagal: GagalRestart,
		Ambang:    BawaanSehatAmbang,
	}

	if url := teksDari(v); url != "" {
		s.Jenis = SehatHTTP
		s.URL = ganti(url, tok)
		return s
	}

	h, ok := petaDari(v)
	if !ok {
		tolak("health bukan string maupun objek")
		return nil
	}

	switch JenisSehat(teksDari(h["type"])) {
	case SehatHTTP, "":
		s.Jenis = SehatHTTP
		s.URL = ganti(teksDari(h["url"]), tok)
		if s.URL == "" {
			tolak("health type http tanpa url")
		}
	case SehatTCP:
		s.Jenis = SehatTCP
		s.Alamat = ganti(teksDari(h["addr"]), tok)
		if s.Alamat == "" {
			tolak("health type tcp tanpa addr")
		}
	case SehatUnix:
		s.Jenis = SehatUnix
		s.Alamat = ganti(teksDari(h["path"]), tok)
		if s.Alamat == "" {
			tolak("health type unix tanpa path")
		}
	case SehatExec:
		s.Jenis = SehatExec
		for _, a := range daftarTeks(h["command"]) {
			s.Perintah = append(s.Perintah, ganti(a, tok))
		}
		if len(s.Perintah) == 0 {
			tolak("health type exec tanpa command")
		}
	default:
		tolak("health.type %q tak dikenal (http|tcp|unix|exec)", teksDari(h["type"]))
		return nil
	}

	bacaDurasi(h, "interval", &s.Interval, tolak)
	bacaDurasi(h, "timeout", &s.Tenggat, tolak)
	bacaDurasi(h, "grace", &s.Tenggang, tolak)
	bacaCacah(h, "failures", 1, &s.Ambang, tolak)

	if g := teksDari(h["on_fail"]); g != "" {
		switch SaatGagal(g) {
		case GagalRestart, GagalLapor:
			s.SaatGagal = SaatGagal(g)
		default:
			tolak("health.on_fail %q tak dikenal (restart|report)", g)
		}
	}
	return s
}

// Sidik adalah hash unit TERNORMALISASI: hanya hal-hal yang mengharuskan proses
// dijalankan ulang kalau berubah — argv, cwd, env. Kebijakan restart, health,
// dan rotasi log SENGAJA di luar: mengubahnya berlaku pada putaran berikutnya
// tanpa perlu memutus proses yang sedang sehat.
//
// Bukan mtime manifest: menyunting deskripsi atau menambah spasi tak boleh
// merestart tujuh daemon.
func (u Unit) Sidik() string {
	h := sha256.New()
	for _, a := range u.Program {
		fmt.Fprintf(h, "%d:%s\n", len(a), a)
	}
	fmt.Fprintf(h, "cwd=%s\n", u.Cwd)
	kunci := make([]string, 0, len(u.Env))
	for k := range u.Env {
		kunci = append(kunci, k)
	}
	sort.Strings(kunci)
	for _, k := range kunci {
		fmt.Fprintf(h, "env %s=%s\n", k, u.Env[k])
	}
	return hex.EncodeToString(h.Sum(nil))[:16]
}

// --- pembantu pembacaan JSON longgar ---

func petaDari(v any) (map[string]any, bool) {
	m, ok := v.(map[string]any)
	return m, ok && len(m) > 0
}

func teksDari(v any) string {
	s, _ := v.(string)
	return s
}

func daftarTeks(v any) []string {
	l, ok := v.([]any)
	if !ok {
		return nil
	}
	out := make([]string, 0, len(l))
	for _, e := range l {
		out = append(out, fmt.Sprint(e))
	}
	return out
}

func angkaDari(v any) (float64, bool) {
	switch n := v.(type) {
	case float64:
		return n, true
	case json.Number:
		f, err := n.Float64()
		return f, err == nil
	}
	return 0, false
}

func bacaDurasi(m map[string]any, kunci string, ke *time.Duration, tolak func(string, ...any)) {
	v, ada := m[kunci]
	if !ada {
		return
	}
	s := teksDari(v)
	if s == "" {
		tolak("%s harus string durasi (mis. \"10s\", \"5m\")", kunci)
		return
	}
	d, err := time.ParseDuration(s)
	if err != nil {
		tolak("%s %q bukan durasi yang sah", kunci, s)
		return
	}
	if d <= 0 {
		tolak("%s harus lebih dari nol", kunci)
		return
	}
	*ke = d
}

// bacaCacah membaca bilangan bulat >= min. Pecahan ditolak alih-alih
// dibulatkan: "failures": 2.5 adalah salah tulis, dan membulatkannya diam-diam
// menghasilkan ambang yang tak pernah dimaksudkan siapa pun.
func bacaCacah(m map[string]any, kunci string, min int, ke *int, tolak func(string, ...any)) {
	v, ada := m[kunci]
	if !ada {
		return
	}
	n, ok := angkaDari(v)
	switch {
	case !ok:
		tolak("%s bukan angka", kunci)
	case n != math.Trunc(n):
		tolak("%s harus bilangan bulat, bukan %v", kunci, n)
	case int(n) < min:
		tolak("%s harus angka >= %d", kunci, min)
	default:
		*ke = int(n)
	}
}

func ukuran(v any) (int64, error) {
	if n, ok := angkaDari(v); ok {
		return int64(n), nil
	}
	s := strings.TrimSpace(strings.ToUpper(teksDari(v)))
	if s == "" {
		return 0, fmt.Errorf("kosong")
	}
	kali := int64(1)
	switch {
	case strings.HasSuffix(s, "KB"):
		kali, s = 1<<10, strings.TrimSuffix(s, "KB")
	case strings.HasSuffix(s, "MB"):
		kali, s = 1<<20, strings.TrimSuffix(s, "MB")
	case strings.HasSuffix(s, "GB"):
		kali, s = 1<<30, strings.TrimSuffix(s, "GB")
	case strings.HasSuffix(s, "B"):
		s = strings.TrimSuffix(s, "B")
	}
	n, err := strconv.ParseInt(strings.TrimSpace(s), 10, 64)
	if err != nil {
		return 0, fmt.Errorf("%q bukan ukuran yang sah", teksDari(v))
	}
	if n <= 0 {
		return 0, fmt.Errorf("harus lebih dari nol")
	}
	return n * kali, nil
}

func sinyal(s string) (syscall.Signal, bool) {
	switch strings.ToUpper(strings.TrimPrefix(strings.ToUpper(s), "SIG")) {
	case "TERM":
		return syscall.SIGTERM, true
	case "INT":
		return syscall.SIGINT, true
	case "QUIT":
		return syscall.SIGQUIT, true
	case "HUP":
		return syscall.SIGHUP, true
	case "KILL":
		return syscall.SIGKILL, true
	case "USR1":
		return syscall.SIGUSR1, true
	case "USR2":
		return syscall.SIGUSR2, true
	}
	return 0, false
}
