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

// The defaults match today's launchd plist behaviour so migrating changes nothing quietly:
//
//	restart on-failure  ≡ KeepAlive{Crashed:true, SuccessfulExit:false}
//	stop TERM then KILL ≡ what launchd does on bootout
//
// One thing is DELIBERATELY different and worth knowing: launchd uses a flat 5-second
// ThrottleInterval and retries forever. Here the delay is exponential 1s→60s AND there is a
// crash-loop limit, so a permanently broken unit stops being retried instead of restarting
// endlessly in silence.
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

	// One missed probe is no proof a daemon is stuck: it is also the shape taken by a
	// machine just waking from sleep, a pooled connection gone stale, and a process racing
	// to bind its port after a restart. Killing a unit on one probe means healthy daemons
	// die every time the laptop lid closes.
	BawaanSehatAmbang = 3

	BawaanLogUkuran int64 = 10 << 20
	BawaanLogSimpan       = 3
)

// FromManifest turns one manifest file into zero or more units.
//
// A manifest that cannot be parsed is NOT skipped silently — it yields a single unit marked
// broken that still appears in the list. In PHP a broken manifest made its daemon vanish
// from discovery, and the next sync then swept its plist away as an orphan: one mistyped
// comma dismantled a healthy daemon, without a single message.
func FromManifest(akar, pathManifest string, asal Origin, isi []byte) []Unit {
	folder := FallbackName(pathManifest, asal)

	var m map[string]any
	if err := json.Unmarshal(isi, &m); err != nil {
		return []Unit{{
			Slug:         folder,
			Origin:       asal,
			PathManifest: pathManifest,
			Broken:       fmt.Sprintf("manifest cannot be parsed: %v", err),
		}}
	}

	var hasil []Unit

	if blok, ada := mapFrom(m["daemon"]); ada {
		// A single block's slug comes from manifest.slug, NOT daemon.name.
		// `plugins/DMigrasi/daemon/dmigrasi/manifest.json` is named "dmigrasid" but has
		// slug "dmigrasi", and every artefact on this machine (plist, runtime dir) uses
		// that slug.
		slug := textFrom(m["slug"])
		if slug == "" {
			slug = folder
		}
		hasil = append(hasil, fromBlock(akar, slug, asal, pathManifest, blok))
	} else if m["daemon"] != nil {
		hasil = append(hasil, Unit{
			Slug: folder, Origin: asal, PathManifest: pathManifest,
			Broken: "field \"daemon\" exists but is not an object",
		})
	}

	daftar, _ := m["daemons"].([]any)
	for i, e := range daftar {
		blok, ok := mapFrom(e)
		if !ok {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Origin: asal, PathManifest: pathManifest,
				Broken: "entry of \"daemons\" is not an object",
			})
			continue
		}
		// An array entry takes its slug from its own `name`, not the package's slug.
		nama := textFrom(blok["name"])
		if nama == "" {
			hasil = append(hasil, Unit{
				Slug: fmt.Sprintf("%s#daemons[%d]", folder, i), Origin: asal, PathManifest: pathManifest,
				Broken: "entry of \"daemons\" without a \"name\" field — its name is its slug",
			})
			continue
		}
		hasil = append(hasil, fromBlock(akar, nama, asal, pathManifest, blok))
	}

	return hasil
}

// FallbackName is the slug used when a manifest names no slug of its own — including when
// the manifest is broken and nothing can be read from it.
//
// For a package manifest that is the parent folder's name (exactly as in PHP). For a dropin
// in units.d the parent folder is ALWAYS "units.d", so using it would give every broken
// dropin the same name — and two of them would then be reported as a slug collision that
// never existed.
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
		Origin:       asal,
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

	// --- port & socket are read FIRST: both become tokens for the other fields ---
	//
	// The order binds. Read after program/health, the {PORT} and {SOCKET} in those would
	// never be substituted and the argv would depart verbatim — a daemon failing to start
	// with arguments that make no sense.
	readCount(b, "port", 1, &u.Port, tolak)
	if u.Port > 65535 {
		tolak("port %d outside range (1-65535)", u.Port)
		u.Port = 0
	}
	if u.Port > 0 {
		tok["{PORT}"] = strconv.Itoa(u.Port)
	}
	if s := textFrom(b["socket"]); s != "" {
		u.Socket = substitute(s, tok)
		tok["{SOCKET}"] = u.Socket
	}

	// --- the token-substituted fields (five, exactly as in PHP) ---

	tokBuild := BuildToken(tok, DaemonSource(akar, pathManifest, slug))
	for _, c := range textList(b["build"]) {
		u.Build = append(u.Build, substitute(c, tokBuild))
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
		// A units.d dropin runs commands already installed on the machine (php artisan
		// queue:work, reverb) and has no daemons/{slug}/. Pointing cwd there means a spawn
		// that fails to chdir — a process that never starts, with an error naming a folder
		// that was never supposed to exist.
		u.Cwd = akar
	} else {
		// For a package unit the default MUST be its daemon source: that is what the PHP
		// DaemonManager uses, and the equivalence of the two is enforced by
		// fixture/setara-plist-proof.sh.
		u.Cwd = DaemonSource(akar, pathManifest, slug)
	}
	u.Env["PATH"] = RuntimePath
	// HOME travels with PATH, and not for tidiness: Caddy — which FrankenPHP embeds —
	// warns "unable to determine directory for user configuration" without it and then
	// writes its config into the cwd. A manifest that declares HOME itself still wins,
	// because the merge below overwrites. Counterpart: DaemonManager::rencana().
	u.Env["HOME"] = Home()
	if env, ok := mapFrom(b["env"]); ok {
		for k, v := range env {
			// Keys are NOT substituted — only values. Same as PHP.
			u.Env[k] = substitute(textFrom(v), tok)
		}
	}

	if len(u.Program) == 0 {
		tolak("field \"program\" is empty — nothing can be run")
	}

	// --- fields new to DRunner ---

	if s := textFrom(b["type"]); s != "" {
		switch Kind(s) {
		case TipeService, TipeOneshot:
			u.Kind = Kind(s)
		default:
			tolak("type %q unknown (service|oneshot)", s)
		}
	}
	if v, ada := b["enabled"]; ada {
		bo, ok := v.(bool)
		if !ok {
			tolak("enabled must be true/false")
		} else {
			u.Aktif = bo
		}
	}
	if s := textFrom(b["restart"]); s != "" {
		switch Restart(s) {
		case RestartSelalu, RestartSaatGagal, RestartTidak:
			u.Restart = Restart(s)
		default:
			tolak("restart %q unknown (always|on-failure|never)", s)
		}
	}
	if bo, ok := mapFrom(b["backoff"]); ok {
		readDuration(bo, "min", &u.Backoff.Min, tolak)
		readDuration(bo, "max", &u.Backoff.Max, tolak)
		if v, ada := bo["factor"]; ada {
			f, ok := numberFrom(v)
			switch {
			case !ok:
				tolak("backoff.factor is not a number")
			case f < 1:
				tolak("backoff.factor %v < 1 — a delay that SHRINKS on every attempt makes a broken unit retry faster", f)
			default:
				u.Backoff.Faktor = f
			}
		}
	}
	if cl, ok := mapFrom(b["crashloop"]); ok {
		if v, ada := cl["restarts"]; ada {
			n, ok := numberFrom(v)
			if !ok || n < 1 {
				tolak("crashloop.restarts must be a number >= 1")
			} else {
				u.CrashLoop.Restart = int(n)
			}
		}
		readDuration(cl, "window", &u.CrashLoop.Jendela, tolak)
	}
	for _, r := range textList(b["requires"]) {
		if r == slug {
			tolak("requires contains itself")
			continue
		}
		u.Butuh = append(u.Butuh, r)
	}
	if s := textFrom(b["stop_signal"]); s != "" {
		sig, ok := signalFor(s)
		if !ok {
			tolak("stop_signal %q unknown", s)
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
				tolak("log.keep must be a number >= 0")
			} else {
				u.Log.Simpan = int(n)
			}
		}
	}

	u.Health = readHealth(b["health"], tok, tolak)

	if j, ok := mapFrom(b["schedule"]); ok {
		if u.Kind != TipeOneshot {
			tolak("schedule only applies to type: oneshot")
		} else if terurai, err := schedule.Parse(j); err != nil {
			tolak("%s", err)
		} else {
			u.Schedule = &terurai
		}
	}
	if u.Kind == TipeOneshot && u.Schedule == nil {
		tolak("type: oneshot without a valid schedule — nothing will ever run it")
	}

	if len(salah) > 0 {
		u.Broken = strings.Join(salah, "; ")
	}
	return u
}

// readHealth accepts TWO shapes: a URL string (the shape six manifests already use today)
// and an object. The old shape had never been read by anyone until now, so turning it into
// an http health check is an activation — and that is deliberate: a field people write but
// nobody consumes is a promise never kept.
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
		tolak("health is neither a string nor an object")
		return nil
	}

	switch HealthKind(textFrom(h["type"])) {
	case SehatHTTP, "":
		s.Jenis = SehatHTTP
		s.URL = substitute(textFrom(h["url"]), tok)
		if s.URL == "" {
			tolak("health type http without url")
		}
	case SehatTCP:
		s.Jenis = SehatTCP
		s.Alamat = substitute(textFrom(h["addr"]), tok)
		if s.Alamat == "" {
			tolak("health type tcp without addr")
		}
	case SehatUnix:
		s.Jenis = SehatUnix
		s.Alamat = substitute(textFrom(h["path"]), tok)
		if s.Alamat == "" {
			tolak("health type unix without path")
		}
	case SehatExec:
		s.Jenis = SehatExec
		for _, a := range textList(h["command"]) {
			s.Perintah = append(s.Perintah, substitute(a, tok))
		}
		if len(s.Perintah) == 0 {
			tolak("health type exec without command")
		}
	default:
		tolak("health.type %q unknown (http|tcp|unix|exec)", textFrom(h["type"]))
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
			tolak("health.on_fail %q unknown (restart|report)", g)
		}
	}
	return s
}

// Fingerprint is a NORMALISED hash of the unit: only the things that require the process to
// be rerun when they change — argv, cwd, env. Restart policy, health and log rotation are
// DELIBERATELY outside it: changing those takes effect on the next round without having to
// interrupt a process that is currently healthy.
//
// Not the manifest's mtime: editing a description or adding whitespace must not restart
// seven daemons.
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

// --- helpers for lenient JSON reading ---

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
		tolak("%s must be a duration string (e.g. \"10s\", \"5m\")", kunci)
		return
	}
	d, err := time.ParseDuration(s)
	if err != nil {
		tolak("%s %q is not a valid duration", kunci, s)
		return
	}
	if d <= 0 {
		tolak("%s must be greater than zero", kunci)
		return
	}
	*ke = d
}

// readCount reads a whole number >= min. Fractions are rejected rather than rounded:
// "failures": 2.5 is a typo, and rounding it quietly yields a threshold nobody ever
// intended.
func readCount(m map[string]any, kunci string, min int, ke *int, tolak func(string, ...any)) {
	v, ada := m[kunci]
	if !ada {
		return
	}
	n, ok := numberFrom(v)
	switch {
	case !ok:
		tolak("%s is not a number", kunci)
	case n != math.Trunc(n):
		tolak("%s must be an integer, not %v", kunci, n)
	case int(n) < min:
		tolak("%s must be a number >= %d", kunci, min)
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
		return 0, fmt.Errorf("empty")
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
		return 0, fmt.Errorf("%q is not a valid size", textFrom(v))
	}
	if n <= 0 {
		return 0, fmt.Errorf("must be greater than zero")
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
