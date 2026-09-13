package unit

import (
	"drunnerd/schedule"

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

// Bawaan disamakan dengan perilaku plist launchd hari ini supaya migrate tidak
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

// FromManifest menerjemahkan satu berkas manifest jadi nol atau lebih unit.
//
// Manifest yang tak bisa diurai TIDAK dilewati diam-diam — ia menghasilkan satu
// unit bertanda rusak yang tetap muncul di daftar. Di PHP, manifest rusak
// membuat daemonnya lenyap dari discovery, lalu plist-nya disapu sebagai yatim
// pada sync berikutnya: satu koma yang salah ketik membongkar daemon yang
// sehat, tanpa satu pun pesan.
func FromManifest(akar, pathManifest string, asal Origin, isi []byte) []Unit {
	folder := FallbackName(pathManifest, asal)

	var m map[string]any
	if err := json.Unmarshal(isi, &m); err != nil {
		return []Unit{{
			Slug:         folder,
			Origin:         asal,
			PathManifest: pathManifest,
			Broken:        fmt.Sprintf("manifest tak bisa diurai: %v", err),
		}}
	}

	var hasil []Unit

	if blok, ada := mapFrom(m["daemon"]); ada {
		// Slug blok tunggal datang dari manifest.slug, BUKAN daemon.name.
		// `plugins/DMigrasi/daemon/dmigrasi/manifest.json` bernama "dmigrasid" tapi berslug
		// "dmigrasi", dan seluruh artefak di mesin ini (plist, runtime dir)
		// memakai slug itu.
		slug := textFrom(m["slug"])
		if slug == "" {
			slug = folder
		}
		hasil = append(hasil, fromBlock(akar, slug, asal, pathManifest, blok))
	} else if m["daemon"] != nil {
		hasil = append(hasil, Unit{
			Slug: folder, Origin: asal, PathManifest: pathManifest,
			Broken: "field \"daemon\" ada tapi bukan objek",
		})
	}

	daftar, _ := m["daemons"].([]any)
	for i, e := range daftar {
		blok, ok := mapFrom(e)
		if !ok {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Origin: asal, PathManifest: pathManifest,
				Broken: "entri \"daemons\" bukan objek",
			})
			continue
		}
		// Entri array berslug dari `name`-nya sendiri, bukan dari slug paket.
		nama := textFrom(blok["name"])
		if nama == "" {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Origin: asal, PathManifest: pathManifest,
				Broken: "entri \"daemons\" tanpa field \"name\" — namanya adalah slug-nya",
			})
			continue
		}
		hasil = append(hasil, fromBlock(akar, nama, asal, pathManifest, blok))
	}

	return hasil
}

// FallbackName adalah slug yang dipakai kalau manifest tak menyebutkan slug-nya
// sendiri — termasuk saat manifestnya rusak dan tak ada yang bisa dibaca darinya.
//
// Untuk manifest paket, itu nama folder induk (persis seperti PHP). Untuk dropin
// di units.d, folder induknya SELALU "units.d", jadi memakainya membuat setiap
// dropin rusak bernama sama — dan dua di antaranya akan dilaporkan sebagai
// bentrokan slug yang tak pernah ada.
func FallbackName(pathManifest string, asal Origin) string {
	if asal == AsalRepo || asal == AsalRuntime {
		nama := filepath.Base(pathManifest)
		return strings.TrimSuffix(nama, filepath.Ext(nama))
	}
	return filepath.Base(filepath.Dir(pathManifest))
}

func fromBlock(akar, slug string, asal Origin, pathManifest string, b map[string]any) Unit {
	b = mergeOSVariant(b)
	tok := Token(akar, pathManifest, slug)

	u := Unit{
		Slug:         slug,
		Origin:         asal,
		PathManifest: pathManifest,
		Nama:         textFrom(b["name"]),
		Runtime:      textFrom(b["runtime"]),
		Kind:         TipeService,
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
	// daemon yang failed menyala dengan argumen yang tak masuk akal.
	readCount(b, "port", 1, &u.Port, tolak)
	if u.Port > 65535 {
		tolak("port %d di luar jangkauan (1-65535)", u.Port)
		u.Port = 0
	}
	if u.Port > 0 {
		tok["{PORT}"] = strconv.Itoa(u.Port)
	}
	if s := textFrom(b["socket"]); s != "" {
		u.Socket = substitute(s, tok)
		tok["{SOCKET}"] = u.Socket
	}

	// --- field yang disubstitusi token (lima, persis seperti PHP) ---

	for _, c := range textList(b["build"]) {
		u.Build = append(u.Build, substitute(c, tok))
	}
	if s := textFrom(b["ready"]); s != "" {
		u.Ready = substitute(s, tok)
	}
	for _, a := range textList(b["program"]) {
		u.Program = append(u.Program, substitute(a, tok))
	}
	if s := textFrom(b["cwd"]); s != "" {
		u.Cwd = substitute(s, tok)
	} else if asal == AsalRepo || asal == AsalRuntime {
		// Dropin units.d menjalankan perintah yang sudah terpasang di mesin
		// (php artisan queue:work, reverb) dan tak punya daemons/{slug}/.
		// Membawakan cwd ke sana berarti spawn yang failed chdir — proses yang
		// tak pernah menyala, dengan galat yang menyebut folder yang memang tak
		// seharusnya ada.
		u.Cwd = akar
	} else {
		// Untuk unit paket, bawaannya HARUS source daemonnya: itu yang dipakai
		// DaemonManager PHP, dan kesetaraan keduanya ditegakkan
		// fixture/setara-plist-proof.sh.
		u.Cwd = DaemonSource(akar, pathManifest, slug)
	}
	u.Env["PATH"] = RuntimePath
	if env, ok := mapFrom(b["env"]); ok {
		for k, v := range env {
			// Key TIDAK disubstitusi — hanya value. Sama seperti PHP.
			u.Env[k] = substitute(textFrom(v), tok)
		}
	}

	if len(u.Program) == 0 {
		tolak("field \"program\" kosong — tak ada yang bisa dijalankan")
	}

	// --- field baru DRunner ---

	if s := textFrom(b["type"]); s != "" {
		switch Kind(s) {
		case TipeService, TipeOneshot:
			u.Kind = Kind(s)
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
	if s := textFrom(b["restart"]); s != "" {
		switch Restart(s) {
		case RestartSelalu, RestartSaatGagal, RestartTidak:
			u.Restart = Restart(s)
		default:
			tolak("restart %q tak dikenal (always|on-failure|never)", s)
		}
	}
	if bo, ok := mapFrom(b["backoff"]); ok {
		readDuration(bo, "min", &u.Backoff.Min, tolak)
		readDuration(bo, "max", &u.Backoff.Max, tolak)
		if v, ada := bo["factor"]; ada {
			f, ok := numberFrom(v)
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
	if cl, ok := mapFrom(b["crashloop"]); ok {
		if v, ada := cl["restarts"]; ada {
			n, ok := numberFrom(v)
			if !ok || n < 1 {
				tolak("crashloop.restarts harus angka >= 1")
			} else {
				u.CrashLoop.Restart = int(n)
			}
		}
		readDuration(cl, "window", &u.CrashLoop.Jendela, tolak)
	}
	for _, r := range textList(b["requires"]) {
		if r == slug {
			tolak("requires memuat dirinya sendiri")
			continue
		}
		u.Butuh = append(u.Butuh, r)
	}
	if s := textFrom(b["stop_signal"]); s != "" {
		sig, ok := signalFor(s)
		if !ok {
			tolak("stop_signal %q tak dikenal", s)
		} else {
			u.SinyalStop = sig
		}
	}
	readDuration(b, "stop_timeout", &u.TenggatStop, tolak)

	if lg, ok := mapFrom(b["log"]); ok {
		if v, ada := lg["max_size"]; ada {
			n, err := size(v)
			if err != nil {
				tolak("log.max_size: %v", err)
			} else {
				u.Log.UkuranMaks = n
			}
		}
		if v, ada := lg["keep"]; ada {
			n, ok := numberFrom(v)
			if !ok || n < 0 {
				tolak("log.keep harus angka >= 0")
			} else {
				u.Log.Simpan = int(n)
			}
		}
	}

	u.Health = readHealth(b["health"], tok, tolak)

	if j, ok := mapFrom(b["schedule"]); ok {
		if u.Kind != TipeOneshot {
			tolak("schedule hanya berlaku untuk type: oneshot")
		} else if terurai, err := schedule.Parse(j); err != nil {
			tolak("%s", err)
		} else {
			u.Schedule = &terurai
		}
	}
	if u.Kind == TipeOneshot && u.Schedule == nil {
		tolak("type: oneshot tanpa schedule yang sah — tak ada yang akan menjalankannya")
	}

	if len(salah) > 0 {
		u.Broken = strings.Join(salah, "; ")
	}
	return u
}

// readHealth menerima DUA bentuk: string URL (bentuk yang sudah dipakai enam
// manifest hari ini) dan objek. Bentuk lama tak pernah dibaca siapa pun sampai
// sekarang, jadi menerjemahkannya jadi health check http adalah pengaktifan —
// dan itu disengaja: field yang ditulis orang tapi tak dikonsumsi siapa pun
// adalah janji yang tak pernah ditepati.
func readHealth(v any, tok map[string]string, tolak func(string, ...any)) *Health {
	if v == nil {
		return nil
	}

	s := &Health{
		Interval:  BawaanSehatInterval,
		Tenggat:   BawaanSehatTenggat,
		Tenggang:  BawaanSehatTenggang,
		OnFailure: GagalRestart,
		Ambang:    BawaanSehatAmbang,
	}

	if url := textFrom(v); url != "" {
		s.Jenis = SehatHTTP
		s.URL = substitute(url, tok)
		return s
	}

	h, ok := mapFrom(v)
	if !ok {
		tolak("health bukan string maupun objek")
		return nil
	}

	switch HealthKind(textFrom(h["type"])) {
	case SehatHTTP, "":
		s.Jenis = SehatHTTP
		s.URL = substitute(textFrom(h["url"]), tok)
		if s.URL == "" {
			tolak("health type http tanpa url")
		}
	case SehatTCP:
		s.Jenis = SehatTCP
		s.Alamat = substitute(textFrom(h["addr"]), tok)
		if s.Alamat == "" {
			tolak("health type tcp tanpa addr")
		}
	case SehatUnix:
		s.Jenis = SehatUnix
		s.Alamat = substitute(textFrom(h["path"]), tok)
		if s.Alamat == "" {
			tolak("health type unix tanpa path")
		}
	case SehatExec:
		s.Jenis = SehatExec
		for _, a := range textList(h["command"]) {
			s.Perintah = append(s.Perintah, substitute(a, tok))
		}
		if len(s.Perintah) == 0 {
			tolak("health type exec tanpa command")
		}
	default:
		tolak("health.type %q tak dikenal (http|tcp|unix|exec)", textFrom(h["type"]))
		return nil
	}

	readDuration(h, "interval", &s.Interval, tolak)
	readDuration(h, "timeout", &s.Tenggat, tolak)
	readDuration(h, "grace", &s.Tenggang, tolak)
	readCount(h, "failures", 1, &s.Ambang, tolak)

	if g := textFrom(h["on_fail"]); g != "" {
		switch OnFailure(g) {
		case GagalRestart, GagalLapor:
			s.OnFailure = OnFailure(g)
		default:
			tolak("health.on_fail %q tak dikenal (restart|report)", g)
		}
	}
	return s
}

// Fingerprint adalah hash unit TERNORMALISASI: hanya hal-hal yang mengharuskan proses
// dijalankan ulang kalau berubah — argv, cwd, env. Kebijakan restart, health,
// dan rotasi log SENGAJA di luar: mengubahnya berlaku pada putaran berikutnya
// tanpa perlu memutus proses yang sedang sehat.
//
// Bukan mtime manifest: menyunting deskripsi atau menambah spasi tak boleh
// merestart tujuh daemon.
func (u Unit) Fingerprint() string {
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

func mapFrom(v any) (map[string]any, bool) {
	m, ok := v.(map[string]any)
	return m, ok && len(m) > 0
}

func textFrom(v any) string {
	s, _ := v.(string)
	return s
}

func textList(v any) []string {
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

func numberFrom(v any) (float64, bool) {
	switch n := v.(type) {
	case float64:
		return n, true
	case json.Number:
		f, err := n.Float64()
		return f, err == nil
	}
	return 0, false
}

func readDuration(m map[string]any, kunci string, ke *time.Duration, tolak func(string, ...any)) {
	v, ada := m[kunci]
	if !ada {
		return
	}
	s := textFrom(v)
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

// readCount membaca bilangan rounded >= min. Pecahan ditolak alih-alih
// dibulatkan: "failures": 2.5 adalah salah tulis, dan membulatkannya diam-diam
// menghasilkan ambang yang tak pernah dimaksudkan siapa pun.
func readCount(m map[string]any, kunci string, min int, ke *int, tolak func(string, ...any)) {
	v, ada := m[kunci]
	if !ada {
		return
	}
	n, ok := numberFrom(v)
	switch {
	case !ok:
		tolak("%s bukan angka", kunci)
	case n != math.Trunc(n):
		tolak("%s harus bilangan rounded, bukan %v", kunci, n)
	case int(n) < min:
		tolak("%s harus angka >= %d", kunci, min)
	default:
		*ke = int(n)
	}
}

func size(v any) (int64, error) {
	if n, ok := numberFrom(v); ok {
		return int64(n), nil
	}
	s := strings.TrimSpace(strings.ToUpper(textFrom(v)))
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
		return 0, fmt.Errorf("%q bukan size yang sah", textFrom(v))
	}
	if n <= 0 {
		return 0, fmt.Errorf("harus lebih dari nol")
	}
	return n * kali, nil
}

func signalFor(s string) (syscall.Signal, bool) {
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
	}
	return platformSignal(s)
}
