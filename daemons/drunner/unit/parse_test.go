package unit

import (
	"path/filepath"
	"syscall"
	"testing"
	"time"
)

// STATED LIMIT for this whole file: what is tested is the TRANSLATION of a manifest into a
// Unit. Not one test here runs a process, touches the filesystem, or proves that the program
// a manifest names actually exists. That this translation matches what the PHP DaemonManager
// used to produce is proven elsewhere — fixture/setara-plist-proof.sh — because only real
// artefacts on the machine can prove it, not assertions written from memory.

const testRoot = "/repo"

func oneUnit(t *testing.T, isi string) Unit {
	t.Helper()
	u := FromManifest(testRoot, "/repo/daemons/sample/manifest.json", AsalCore, []byte(isi))
	if len(u) != 1 {
		t.Fatalf("want exactly 1 unit, got %d", len(u))
	}
	return u[0]
}

func TestSingleBlockSlugComesFromManifestSlugNotDaemonName(t *testing.T) {
	// dmigrasi is named "dmigrasid" but has slug "dmigrasi", and EVERY artefact on the
	// machine (plist, storage/daemons/<slug>) uses that slug. Reading it from name would
	// give birth to a new unit called dmigrasid whose runtime dir is empty — without a
	// single error.
	u := oneUnit(t, `{"slug":"dmigrasi","daemon":{"name":"dmigrasid","program":["x"]}}`)
	if u.Slug != "dmigrasi" {
		t.Fatalf("slug = %q, want dmigrasi — artifacts on the machine use the slug, not the name", u.Slug)
	}
	if u.Nama != "dmigrasid" {
		t.Fatalf("name = %q, want dmigrasid (informational, still carried)", u.Nama)
	}
}

func TestSingleBlockSlugFallsBackToFolderNameWhenEmpty(t *testing.T) {
	u := oneUnit(t, `{"daemon":{"program":["x"]}}`)
	if u.Slug != "sample" {
		t.Fatalf("slug = %q, want sample (name of the manifest's parent folder)", u.Slug)
	}
}

func TestDaemonsEntrySlugComesFromItsOwnName(t *testing.T) {
	// The OPPOSITE rule from the single block, and both live in one and the same manifest
	// (DCode: daemon=termd with slug dcode, daemons[0]=dcode-agent).
	us := FromManifest(testRoot, "/repo/plugins/DCode/manifest.json", AsalPlugin,
		[]byte(`{"slug":"dcode","daemon":{"name":"termd","program":["a"]},
		         "daemons":[{"name":"dcode-agent","program":["b"]}]}`))
	if len(us) != 2 {
		t.Fatalf("want 2 units from one manifest, got %d", len(us))
	}
	got := map[string]bool{us[0].Slug: true, us[1].Slug: true}
	if !got["dcode"] || !got["dcode-agent"] {
		t.Fatalf("slug = %v, want {dcode, dcode-agent}", got)
	}
}

func TestDaemonsEntryWithoutNameReportedNotSkipped(t *testing.T) {
	// PHP skipped it silently. An entry that vanishes without trace cannot be told apart
	// from an entry that was never written.
	us := FromManifest(testRoot, "/repo/daemons/x/manifest.json", AsalCore,
		[]byte(`{"slug":"x","daemons":[{"program":["a"]}]}`))
	if len(us) != 1 {
		t.Fatalf("want 1 unit (the broken one), got %d", len(us))
	}
	if us[0].Valid() {
		t.Fatal("entry without name accepted silently — it must show up as broken")
	}
}

func TestBrokenManifestBecomesBrokenUnitNotMissing(t *testing.T) {
	// In PHP this meant the daemon vanished from discovery and its plist was then swept away
	// as an orphan: one mistyped comma dismantled a healthy daemon.
	us := FromManifest(testRoot, "/repo/daemons/x/manifest.json", AsalCore, []byte(`{ "daemon": }`))
	if len(us) != 1 {
		t.Fatalf("broken manifest produced %d units, want 1 marked broken", len(us))
	}
	if us[0].Valid() {
		t.Fatal("broken manifest passed as a valid unit")
	}
}

func TestDropinUnitSlugFromFileNameNotParentFolder(t *testing.T) {
	// Every dropin's parent folder is ALWAYS "units.d". Using it would give two broken
	// dropins the same name, then report them as a slug collision that never existed.
	a := FallbackName("/repo/daemons/drunner/units.d/queue.json", AsalRepo)
	b := FallbackName("/repo/daemons/drunner/units.d/reverb.json", AsalRepo)
	if a != "queue" || b != "reverb" {
		t.Fatalf("dropin fallback name = %q & %q, want queue & reverb", a, b)
	}
	if p := FallbackName("/repo/daemons/metrics/manifest.json", AsalCore); p != "metrics" {
		t.Fatalf("package fallback name = %q, want metrics (parent folder)", p)
	}
}

func TestTokensSubstitutedInFivePlacesOnly(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{
		"program":["{RUNTIME}/m","-db","{RUNTIME}/m.sqlite"],
		"ready":"{RUNTIME}/m",
		"build":["go build -o {RUNTIME}/m ."],
		"cwd":"{SOURCE}",
		"env":{"AKAR":"{ROOT}"}}}`)

	mau := filepath.Join(testRoot, "storage/daemons/m")
	if u.Program[0] != mau+"/m" || u.Program[2] != mau+"/m.sqlite" {
		t.Fatalf("program not substituted: %v", u.Program)
	}
	if u.Ready != mau+"/m" {
		t.Fatalf("ready = %q", u.Ready)
	}
	if u.Build[0] != "go build -o "+filepath.Join("..", "..", "storage", "daemons", "m")+"/m ." {
		t.Fatalf("build = %q", u.Build[0])
	}
	if u.Cwd != filepath.Join(testRoot, "daemons/sample") {
		t.Fatalf("cwd = %q", u.Cwd)
	}
	if u.Env["AKAR"] != testRoot {
		t.Fatalf("env value = %q", u.Env["AKAR"])
	}
}

func TestBuildTokensRelativeToSourceSoSpacesCannotSplitTheShellCommand(t *testing.T) {
	akar := filepath.Join(string(filepath.Separator), "proyek saya", "core")
	manifest := filepath.Join(akar, "plugins", "Paket", "manifest.json")
	us := FromManifest(akar, manifest, AsalPlugin, []byte(`{"slug":"x","daemon":{
		"program":["{RUNTIME}/xd"],
		"ready":"{RUNTIME}/xd",
		"build":["go build -o {RUNTIME}/xd {SOURCE} {ROOT}"]}}`))
	if len(us) != 1 {
		t.Fatalf("want exactly 1 unit, got %d", len(us))
	}
	u := us[0]

	mauBuild := "go build -o " + filepath.Join("..", "..", "..", "..", "storage", "daemons", "x") + "/xd . " +
		filepath.Join("..", "..", "..", "..")
	if u.Build[0] != mauBuild {
		t.Fatalf("build = %q, want %q", u.Build[0], mauBuild)
	}

	// Control: outside the shell the same token stays absolute, spaces included.
	runtimeAbs := filepath.Join(akar, "storage", "daemons", "x")
	if u.Program[0] != runtimeAbs+"/xd" || u.Ready != runtimeAbs+"/xd" {
		t.Fatalf("program/ready must stay absolute: %v / %q", u.Program, u.Ready)
	}
}

func TestEnvKeysAreNOTSubstituted(t *testing.T) {
	// PHP substitutes values only. Substituting keys as well would give birth to variables
	// named after paths — and nobody would notice until the daemon complained about a
	// missing variable.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"{ROOT}":"nilai"}}}`)
	if _, ada := u.Env["{ROOT}"]; !ada {
		t.Fatalf("env key was substituted too: %v", u.Env)
	}
}

func TestSubstitutionIsNotRecursive(t *testing.T) {
	// PHP's strtr is a single pass. Were the result substituted again, a path that happens
	// to contain "{ROOT}" would explode into something nobody ever wrote.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"A":"{ROOT}"}}}`)
	if u.Env["A"] != testRoot {
		t.Fatalf("env A = %q, want %q after a single substitution", u.Env["A"], testRoot)
	}
}

func TestRuntimePATHAlwaysPresentAndManifestOverridable(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"]}}`)
	if u.Env["PATH"] != RuntimePath {
		t.Fatalf("PATH bawaan = %q", u.Env["PATH"])
	}
	u2 := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"PATH":"/khusus"}}}`)
	if u2.Env["PATH"] != "/khusus" {
		t.Fatalf("manifest PATH did not override: %q", u2.Env["PATH"])
	}
}

func TestEmptyProgramRejected(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"build":["x"]}}`)
	if u.Valid() {
		t.Fatal("unit without program accepted — nothing can be run")
	}
}

func TestLegacyHealthStringBecomesHTTPCheck(t *testing.T) {
	// Six manifests in this repo write health as a URL string, and until now nothing read
	// it. Translating it activates a promise written long ago.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"health":"http://127.0.0.1:3030/healthz"}}`)
	if u.Health == nil {
		t.Fatal("string-form health ignored")
	}
	if u.Health.Jenis != SehatHTTP || u.Health.URL != "http://127.0.0.1:3030/healthz" {
		t.Fatalf("health = %+v", u.Health)
	}
	if u.Health.OnFailure != GagalRestart {
		t.Fatalf("default on_fail = %q, want restart", u.Health.OnFailure)
	}
	// This short form is what six production manifests use. Should the threshold default
	// fail to reach here, all six go back to dying on the FIRST probe failure — without a
	// single error, and without anything changing in the manifests.
	if u.Health.Ambang != BawaanSehatAmbang {
		t.Fatalf("default threshold = %d, want %d", u.Health.Ambang, BawaanSehatAmbang)
	}
	if u.Health.Tenggat != BawaanSehatTenggat {
		t.Fatalf("default deadline = %v, want %v", u.Health.Tenggat, BawaanSehatTenggat)
	}
}

func TestHealthConsecutiveFailureThreshold(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"health":{
		"type":"tcp","addr":"127.0.0.1:1","failures":1}}}`)
	if u.Health.Ambang != 1 {
		t.Fatalf("failures = %d, want 1", u.Health.Ambang)
	}

	for _, isi := range []string{
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":0}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":-1}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":"tiga"}}}`,
		// Rounded silently, the threshold becomes a number nobody ever intended.
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":2.5}}}`,
	} {
		if oneUnit(t, isi).Valid() {
			t.Fatalf("invalid failures accepted: %s", isi)
		}
	}
}

func TestHealthObjectFormAndItsGrace(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"health":{
		"type":"tcp","addr":"127.0.0.1:1","grace":"45s","on_fail":"report"}}}`)
	if u.Health.Jenis != SehatTCP || u.Health.Alamat != "127.0.0.1:1" {
		t.Fatalf("health = %+v", u.Health)
	}
	if u.Health.Tenggang != 45*time.Second {
		t.Fatalf("grace = %v", u.Health.Tenggang)
	}
	if u.Health.OnFailure != GagalLapor {
		t.Fatalf("on_fail = %q", u.Health.OnFailure)
	}
}

func TestHealthWithoutTargetRejected(t *testing.T) {
	for _, isi := range []string{
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"http"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"exec"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"burung"}}}`,
	} {
		if oneUnit(t, isi).Valid() {
			t.Fatalf("health without target accepted: %s", isi)
		}
	}
}

func TestOneshotWithoutScheduleRejectedAndViceVersa(t *testing.T) {
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"type":"oneshot"}}`).Valid() {
		t.Fatal("oneshot without schedule accepted — nothing will ever run it")
	}
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"schedule":{"cron":"* * * * *"}}}`).Valid() {
		t.Fatal("schedule on a service accepted — it would never be used")
	}
}

// Before there was a scheduler the schedule block was accepted verbatim without anyone
// reading it — "setiap hari" passed through intact. Now it is parsed, and a manifest whose
// setting cannot apply is rejected rather than ignored.
func TestScheduleParsedAndNonsenseRejected(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"*/5 * * * *","overlap":"queue","timeout":"90s"}}}`)
	if !u.Valid() {
		t.Fatalf("valid schedule rejected: %s", u.Broken)
	}
	if u.Schedule == nil || u.Schedule.Cron == nil {
		t.Fatal("schedule not parsed into a typed schedule")
	}
	if u.Schedule.Overlap != "queue" || u.Schedule.Tenggat != 90*time.Second {
		t.Fatalf("schedule settings unreadable: %+v", u.Schedule)
	}

	for _, isi := range []string{
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"setiap hari"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"interval":"60s"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"* * * * *","every":"60s"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"0 0 30 2 *"}}}`,
	} {
		if oneUnit(t, isi).Valid() {
			t.Fatalf("schedule that cannot apply accepted: %s", isi)
		}
	}
}

func TestBackoffFactorBelowOneRejected(t *testing.T) {
	// A factor < 1 makes the delay SHRINK with each attempt: a broken unit is retried ever
	// faster, exactly the opposite of the point.
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"backoff":{"factor":0.5}}}`).Valid() {
		t.Fatal("backoff.factor 0.5 accepted")
	}
}

func TestBadDurationRejectedWithItsValue(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"stop_timeout":"selamanya"}}`)
	if u.Valid() {
		t.Fatal("invalid duration accepted")
	}
	if !contains(u.Broken, "selamanya") {
		t.Fatalf("message does not mention the value: %q", u.Broken)
	}
}

func TestSelfRequiresRejected(t *testing.T) {
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"requires":["m"]}}`).Valid() {
		t.Fatal("self-requires accepted — it could never start")
	}
}

func TestAllErrorsCollectedNotJustTheFirst(t *testing.T) {
	// Rejecting on the first error turns fixing it into a repeated guessing game: correct
	// one, run again, find another.
	u := oneUnit(t, `{"slug":"m","daemon":{"restart":"kadang","type":"aneh","stop_timeout":"lama"}}`)
	for _, potongan := range []string{"program", "kadang", "aneh", "lama"} {
		if !contains(u.Broken, potongan) {
			t.Fatalf("broken message does not mention %q: %q", potongan, u.Broken)
		}
	}
}

func TestStopSignalRecognizedWithOrWithoutSIGPrefix(t *testing.T) {
	for _, s := range []string{"INT", "SIGINT", "sigint"} {
		u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"stop_signal":"`+s+`"}}`)
		if !u.Valid() || u.SinyalStop != syscall.SIGINT {
			t.Fatalf("stop_signal %q = %v (valid=%v)", s, u.SinyalStop, u.Valid())
		}
	}
}

func TestLogSizeAcceptsUnitsAndPlainNumbers(t *testing.T) {
	kasus := map[string]int64{`"4KB"`: 4 << 10, `"10MB"`: 10 << 20, `2048`: 2048}
	for tulis, mau := range kasus {
		u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"log":{"max_size":`+tulis+`}}}`)
		if !u.Valid() || u.Log.UkuranMaks != mau {
			t.Fatalf("max_size %s = %d, want %d (valid=%v: %s)", tulis, u.Log.UkuranMaks, mau, u.Valid(), u.Broken)
		}
	}
}

func TestFingerprintChangesOnlyForArgvCwdEnv(t *testing.T) {
	// This is what keeps a reload from restarting seven daemons every time someone tidies
	// up a manifest.
	dasar := oneUnit(t, `{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"}}}`)

	sama := []string{
		`{"slug":"m","description":"deskripsi baru","daemon":{"program":["x","-a"],"env":{"A":"1"}}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"},"restart":"always"}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"},"log":{"keep":9}}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"},"health":"http://x/z"}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"},"health":{"type":"tcp","addr":"a:1","failures":9}}}`,
	}
	for _, isi := range sama {
		if s := oneUnit(t, isi).Fingerprint(); s != dasar.Fingerprint() {
			t.Fatalf("fingerprint changed although argv/cwd/env are the same — reload would cut a healthy process:\n%s", isi)
		}
	}

	beda := []string{
		`{"slug":"m","daemon":{"program":["x","-b"],"env":{"A":"1"}}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"2"}}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1","B":"1"}}}`,
		`{"slug":"m","daemon":{"program":["x","-a"],"env":{"A":"1"},"cwd":"/lain"}}`,
	}
	for _, isi := range beda {
		if s := oneUnit(t, isi).Fingerprint(); s == dasar.Fingerprint() {
			t.Fatalf("fingerprint did NOT change although argv/cwd/env did — the change would never apply:\n%s", isi)
		}
	}
}

func TestFingerprintUnaffectedByEnvOrder(t *testing.T) {
	// Go maps are unordered. A fingerprint that follows iteration order would differ between
	// processes, and every reload would restart everything.
	a := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"A":"1","B":"2","C":"3"}}}`)
	for i := 0; i < 50; i++ {
		b := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"C":"3","B":"2","A":"1"}}}`)
		if a.Fingerprint() != b.Fingerprint() {
			t.Fatal("fingerprint changed between computations of the same content")
		}
	}
}

func TestFingerprintDistinguishesDifferentlyJoinedArgv(t *testing.T) {
	// ["ab","c"] and ["a","bc"] produce different command lines. A fingerprint that merely
	// concatenates strings would treat them as the same.
	a := oneUnit(t, `{"slug":"m","daemon":{"program":["ab","c"]}}`)
	b := oneUnit(t, `{"slug":"m","daemon":{"program":["a","bc"]}}`)
	if a.Fingerprint() == b.Fingerprint() {
		t.Fatal("different argv produced the same fingerprint")
	}
}

func TestBackoffDelayGrowsThenStopsAtMax(t *testing.T) {
	b := Backoff{Min: time.Second, Max: 8 * time.Second, Faktor: 2}
	mau := []time.Duration{1, 2, 4, 8, 8, 8}
	for i, m := range mau {
		if got := b.Delay(i); got != m*time.Second {
			t.Fatalf("Delay(%d) = %v, want %v", i, got, m*time.Second)
		}
	}
	if got := b.Delay(-3); got != time.Second {
		t.Fatalf("Delay(negatif) = %v, want minimum", got)
	}
}

func contains(s, sub string) bool {
	for i := 0; i+len(sub) <= len(s); i++ {
		if s[i:i+len(sub)] == sub {
			return true
		}
	}
	return false
}

// --- port & socket ---

// {PORT} and {SOCKET} have to be substituted in EVERY place that accepts tokens, not only in
// program. A manifest that writes the port once and then uses it in argv and in the health
// URL is the only shape that cannot drift silently — three numbers written separately differ
// sooner or later, and a health check pointing at the wrong port reports a healthy daemon as
// dead.
func TestPortAndSocketAvailableAsTokens(t *testing.T) {
	u := oneUnit(t, `{"slug":"x","daemon":{
		"port": 3030,
		"socket": "{RUNTIME}/x.sock",
		"program":["{RUNTIME}/xd","-addr","127.0.0.1:{PORT}","--uds","{SOCKET}"],
		"env":{"ALAMAT":"127.0.0.1:{PORT}","SOCK":"{SOCKET}"},
		"health":{"type":"http","url":"http://127.0.0.1:{PORT}/healthz"}}}`)

	if u.Broken != "" {
		t.Fatalf("broken unit: %s", u.Broken)
	}
	sock := filepath.Join(testRoot, "storage", "daemons", "x") + "/x.sock"
	if u.Port != 3030 || u.Socket != sock {
		t.Fatalf("port/socket = %d / %q, want 3030 / %q", u.Port, u.Socket, sock)
	}
	mau := []string{filepath.Join(testRoot, "storage", "daemons", "x") + "/xd", "-addr", "127.0.0.1:3030", "--uds", sock}
	for i := range mau {
		if u.Program[i] != mau[i] {
			t.Fatalf("program[%d] = %q, want %q", i, u.Program[i], mau[i])
		}
	}
	if u.Env["ALAMAT"] != "127.0.0.1:3030" || u.Env["SOCK"] != sock {
		t.Fatalf("env not substituted: %v", u.Env)
	}
	if u.Health == nil || u.Health.URL != "http://127.0.0.1:3030/healthz" {
		t.Fatalf("health url = %+v", u.Health)
	}
}

// A manifest that does NOT declare a port leaves {PORT} as it is rather than replacing it
// with nothing. The argument "-addr 127.0.0.1:" fails to start with an error that never
// mentions the manifest at all; an intact "{PORT}" at least points at the cause.
func TestUnknownPortTokenLeftIntact(t *testing.T) {
	u := oneUnit(t, `{"slug":"x","daemon":{"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	if u.Program[2] != "127.0.0.1:{PORT}" {
		t.Fatalf("program[2] = %q, want unchanged 127.0.0.1:{PORT}", u.Program[2])
	}
}

func TestBadPortRejected(t *testing.T) {
	for _, k := range []struct{ nama, isi, pesan string }{
		{"zero", `"port": 0`, "port must be a number >= 1"},
		{"negative", `"port": -1`, "port must be a number >= 1"},
		{"fraction", `"port": 30.5`, "port must be an integer"},
		{"text", `"port": "3030"`, "port is not a number"},
		{"too large", `"port": 70000`, "outside range"},
	} {
		t.Run(k.nama, func(t *testing.T) {
			u := oneUnit(t, `{"slug":"x","daemon":{`+k.isi+`,"program":["xd"]}}`)
			if u.Valid() {
				t.Fatalf("port %s accepted silently", k.nama)
			}
			if !contains(u.Broken, k.pesan) {
				t.Fatalf("reason = %q, want it to contain %q", u.Broken, k.pesan)
			}
		})
	}
}

// Port and socket must NOT enter the fingerprint while unused in argv: declaring them is
// metadata, and metadata that restarts processes turns adding one line to a manifest into an
// action that interrupts service.
func TestPortAndSocketOutsideFingerprintWhileUnusedInArgv(t *testing.T) {
	tanpa := oneUnit(t, `{"slug":"x","daemon":{"program":["xd","-addr","127.0.0.1:3030"]}}`)
	dengan := oneUnit(t, `{"slug":"x","daemon":{"port":3030,"socket":"/tmp/x.sock","program":["xd","-addr","127.0.0.1:3030"]}}`)
	if tanpa.Fingerprint() != dengan.Fingerprint() {
		t.Fatalf("fingerprint changed only because port/socket was declared — adding metadata would restart the daemon")
	}
}

// And conversely: once {PORT} IS used in argv, changing the port genuinely has to restart.
// Otherwise the new value never takes effect.
func TestPortUsedInArgvChangesFingerprint(t *testing.T) {
	a := oneUnit(t, `{"slug":"x","daemon":{"port":3030,"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	b := oneUnit(t, `{"slug":"x","daemon":{"port":3031,"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	if a.Fingerprint() == b.Fingerprint() {
		t.Fatalf("same fingerprint although the port used by argv changed — the change would never apply")
	}
}

// Tokenising a manifest whose final argv is unchanged must restart nothing. This is what
// made the tidy-up in B1 possible without interrupting seven daemons.
func TestTokenizingManifestDoesNotChangeFingerprint(t *testing.T) {
	harfiah := oneUnit(t, `{"slug":"x","daemon":{
		"program":["xd","-addr","127.0.0.1:3030"],
		"health":"http://127.0.0.1:3030/healthz"}}`)
	bertoken := oneUnit(t, `{"slug":"x","daemon":{
		"port":3030,
		"program":["xd","-addr","127.0.0.1:{PORT}"],
		"health":"http://127.0.0.1:{PORT}/healthz"}}`)
	if harfiah.Fingerprint() != bertoken.Fingerprint() {
		t.Fatalf("fingerprint changed by tokenization of identical argv")
	}
	if harfiah.Health.URL != bertoken.Health.URL {
		t.Fatalf("health url berbeda: %q vs %q", harfiah.Health.URL, bertoken.Health.URL)
	}
}

// DaemonSource has three branches, and taking the wrong one does not shout: the build runs
// in the wrong folder, or cwd points at a directory that does not exist. PHP
// (DaemonManager::sourceFor) has to answer identically for all three.
func TestDaemonSourcePerBranch(t *testing.T) {
	kasus := []struct {
		nama, manifest, slug, mau string
	}{
		{"core uses its own manifest folder",
			"/repo/daemons/p2p/manifest.json", "p2p", "/repo/daemons/p2p"},
		{"plugin nested per daemon slug",
			"/repo/plugins/DCode/manifest.json", "dcode-agent", "/repo/plugins/DCode/daemon/dcode-agent"},
		{"widget nested per daemon slug",
			"/repo/widgets/Metrics/manifest.json", "metrics", "/repo/widgets/Metrics/daemon/metrics"},
		{"units.d dropin stays in daemons/{slug}",
			"/repo/daemons/drunner/units.d/x.json", "x", "/repo/daemons/x"},
	}

	for _, k := range kasus {
		if got := DaemonSource(testRoot, k.manifest, k.slug); got != filepath.FromSlash(k.mau) {
			t.Errorf("%s: DaemonSource = %q, want %q", k.nama, got, k.mau)
		}
	}
}

// Two daemons from ONE package manifest must have different sources. Were both to land in
// the same folder, the second build would overwrite the first one's artefact and the loser
// would merely look like a daemon that "does not start".
func TestTwoDaemonsOnePackageHaveDifferentSources(t *testing.T) {
	us := FromManifest(testRoot, "/repo/plugins/DCode/manifest.json", AsalPlugin,
		[]byte(`{"slug":"dcode","daemon":{"name":"termd","program":["a"],"cwd":"{SOURCE}"},
		         "daemons":[{"name":"dcode-agent","program":["b"],"cwd":"{SOURCE}"}]}`))
	if len(us) != 2 {
		t.Fatalf("want 2 units, got %d", len(us))
	}
	if us[0].Cwd == us[1].Cwd {
		t.Fatalf("kedua daemon berbagi source %q", us[0].Cwd)
	}
}
