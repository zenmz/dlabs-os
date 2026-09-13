package unit

import (
	"path/filepath"
	"syscall"
	"testing"
	"time"
)

// BATAS YANG DINYATAKAN untuk seluruh berkas ini: yang diuji adalah
// PENERJEMAHAN manifest jadi Unit. Tak satu pun uji di sini menjalankan proses,
// menyentuh filesystem, atau membuktikan bahwa program yang disebut manifest
// benar-benar ada. Kesetaraan hasil terjemahan ini dengan yang dulu dihasilkan
// DaemonManager PHP dibuktikan di tempat lain — fixture/setara-plist-proof.sh —
// karena yang bisa membuktikannya cuma artefak nyata di mesin, bukan asersi
// yang ditulis dari ingatan.

const testRoot = "/repo"

func oneUnit(t *testing.T, isi string) Unit {
	t.Helper()
	u := FromManifest(testRoot, "/repo/daemons/sample/manifest.json", AsalCore, []byte(isi))
	if len(u) != 1 {
		t.Fatalf("mau tepat 1 unit, dapat %d", len(u))
	}
	return u[0]
}

func TestSingleBlockSlugComesFromManifestSlugNotDaemonName(t *testing.T) {
	// dmigrasi bernama "dmigrasid" tapi berslug "dmigrasi", dan SELURUH artefak
	// di mesin (plist, storage/daemons/<slug>) memakai slug itu. Membacanya dari
	// name akan melahirkan unit baru bernama dmigrasid yang runtime dir-nya
	// kosong — tanpa satu galat pun.
	u := oneUnit(t, `{"slug":"dmigrasi","daemon":{"name":"dmigrasid","program":["x"]}}`)
	if u.Slug != "dmigrasi" {
		t.Fatalf("slug = %q, mau dmigrasi — artefak di mesin memakai slug, bukan name", u.Slug)
	}
	if u.Nama != "dmigrasid" {
		t.Fatalf("name = %q, mau dmigrasid (informatif, tetap dibawa)", u.Nama)
	}
}

func TestSingleBlockSlugFallsBackToFolderNameWhenEmpty(t *testing.T) {
	u := oneUnit(t, `{"daemon":{"program":["x"]}}`)
	if u.Slug != "sample" {
		t.Fatalf("slug = %q, mau sample (nama folder induk manifest)", u.Slug)
	}
}

func TestDaemonsEntrySlugComesFromItsOwnName(t *testing.T) {
	// Aturan yang BERLAWANAN dengan blok tunggal, dan keduanya hidup di satu
	// manifest yang sama (DCode: daemon=termd berslug dcode, daemons[0]=dcode-agent).
	us := FromManifest(testRoot, "/repo/plugins/DCode/manifest.json", AsalPlugin,
		[]byte(`{"slug":"dcode","daemon":{"name":"termd","program":["a"]},
		         "daemons":[{"name":"dcode-agent","program":["b"]}]}`))
	if len(us) != 2 {
		t.Fatalf("mau 2 unit dari satu manifest, dapat %d", len(us))
	}
	got := map[string]bool{us[0].Slug: true, us[1].Slug: true}
	if !got["dcode"] || !got["dcode-agent"] {
		t.Fatalf("slug = %v, mau {dcode, dcode-agent}", got)
	}
}

func TestDaemonsEntryWithoutNameReportedNotSkipped(t *testing.T) {
	// PHP melewatinya diam-diam. Entri yang hilang tanpa jejak tak bisa
	// dibedakan dari entri yang tak pernah ditulis.
	us := FromManifest(testRoot, "/repo/daemons/x/manifest.json", AsalCore,
		[]byte(`{"slug":"x","daemons":[{"program":["a"]}]}`))
	if len(us) != 1 {
		t.Fatalf("mau 1 unit (yang rusak), dapat %d", len(us))
	}
	if us[0].Valid() {
		t.Fatal("entri tanpa name diterima diam-diam — ia harus muncul sebagai rusak")
	}
}

func TestBrokenManifestBecomesBrokenUnitNotMissing(t *testing.T) {
	// Di PHP ini berarti daemonnya lenyap dari discovery lalu plist-nya disapu
	// sebagai yatim: satu koma salah ketik membongkar daemon yang sehat.
	us := FromManifest(testRoot, "/repo/daemons/x/manifest.json", AsalCore, []byte(`{ "daemon": }`))
	if len(us) != 1 {
		t.Fatalf("manifest rusak menghasilkan %d unit, mau 1 yang bertanda rusak", len(us))
	}
	if us[0].Valid() {
		t.Fatal("manifest rusak lolos sebagai unit sah")
	}
}

func TestDropinUnitSlugFromFileNameNotParentFolder(t *testing.T) {
	// Folder induk tiap dropin SELALU "units.d". Memakainya membuat dua dropin
	// rusak bernama sama, lalu dilaporkan sebagai bentrokan slug yang tak
	// pernah ada.
	a := FallbackName("/repo/daemons/drunner/units.d/queue.json", AsalRepo)
	b := FallbackName("/repo/daemons/drunner/units.d/reverb.json", AsalRepo)
	if a != "queue" || b != "reverb" {
		t.Fatalf("nama cadangan dropin = %q & %q, mau queue & reverb", a, b)
	}
	if p := FallbackName("/repo/daemons/metrics/manifest.json", AsalCore); p != "metrics" {
		t.Fatalf("nama cadangan paket = %q, mau metrics (folder induk)", p)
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
		t.Fatalf("program tak tersubstitusi: %v", u.Program)
	}
	if u.Ready != mau+"/m" {
		t.Fatalf("ready = %q", u.Ready)
	}
	if u.Build[0] != "go build -o "+mau+"/m ." {
		t.Fatalf("build = %q", u.Build[0])
	}
	if u.Cwd != filepath.Join(testRoot, "daemons/sample") {
		t.Fatalf("cwd = %q", u.Cwd)
	}
	if u.Env["AKAR"] != testRoot {
		t.Fatalf("env value = %q", u.Env["AKAR"])
	}
}

func TestEnvKeysAreNOTSubstituted(t *testing.T) {
	// PHP hanya menyubstitusi value. Menyubstitusi key juga akan melahirkan
	// variabel bernama path — dan tak ada yang akan menyadarinya sampai daemon
	// mengeluh soal variabel yang hilang.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"{ROOT}":"nilai"}}}`)
	if _, ada := u.Env["{ROOT}"]; !ada {
		t.Fatalf("key env ikut tersubstitusi: %v", u.Env)
	}
}

func TestSubstitutionIsNotRecursive(t *testing.T) {
	// strtr PHP satu lintasan. Kalau hasilnya disubstitusi ulang, sebuah path
	// yang kebetulan memuat "{ROOT}" akan meledak jadi sesuatu yang tak pernah
	// ditulis siapa pun.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"A":"{ROOT}"}}}`)
	if u.Env["A"] != testRoot {
		t.Fatalf("env A = %q, mau %q sekali substitusi", u.Env["A"], testRoot)
	}
}

func TestRuntimePATHAlwaysPresentAndManifestOverridable(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"]}}`)
	if u.Env["PATH"] != RuntimePath {
		t.Fatalf("PATH bawaan = %q", u.Env["PATH"])
	}
	u2 := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"PATH":"/khusus"}}}`)
	if u2.Env["PATH"] != "/khusus" {
		t.Fatalf("PATH manifest tak menimpa: %q", u2.Env["PATH"])
	}
}

func TestEmptyProgramRejected(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"build":["x"]}}`)
	if u.Valid() {
		t.Fatal("unit tanpa program diterima — tak ada yang bisa dijalankan")
	}
}

func TestLegacyHealthStringBecomesHTTPCheck(t *testing.T) {
	// Enam manifest di repo ini menulis health sebagai string URL, dan sampai
	// sekarang tak ada yang membacanya. Menerjemahkannya adalah pengaktifan
	// janji yang sudah lama tertulis.
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"health":"http://127.0.0.1:3030/healthz"}}`)
	if u.Health == nil {
		t.Fatal("health bentuk string diabaikan")
	}
	if u.Health.Jenis != SehatHTTP || u.Health.URL != "http://127.0.0.1:3030/healthz" {
		t.Fatalf("health = %+v", u.Health)
	}
	if u.Health.OnFailure != GagalRestart {
		t.Fatalf("on_fail bawaan = %q, mau restart", u.Health.OnFailure)
	}
	// Bentuk pendek ini yang dipakai enam manifest produksi. Kalau default
	// ambang tak sampai ke sini, keenamnya kembali mati pada kegagalan probe
	// PERTAMA — tanpa satu galat pun, dan tanpa ada yang berubah di manifest.
	if u.Health.Ambang != BawaanSehatAmbang {
		t.Fatalf("ambang bawaan = %d, mau %d", u.Health.Ambang, BawaanSehatAmbang)
	}
	if u.Health.Tenggat != BawaanSehatTenggat {
		t.Fatalf("tenggat bawaan = %v, mau %v", u.Health.Tenggat, BawaanSehatTenggat)
	}
}

func TestHealthConsecutiveFailureThreshold(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"health":{
		"type":"tcp","addr":"127.0.0.1:1","failures":1}}}`)
	if u.Health.Ambang != 1 {
		t.Fatalf("failures = %d, mau 1", u.Health.Ambang)
	}

	for _, isi := range []string{
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":0}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":-1}}}`,
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":"tiga"}}}`,
		// Dibulatkan diam-diam, ambangnya jadi angka yang tak pernah dimaksudkan siapa pun.
		`{"slug":"m","daemon":{"program":["x"],"health":{"type":"tcp","addr":"a:1","failures":2.5}}}`,
	} {
		if oneUnit(t, isi).Valid() {
			t.Fatalf("failures tak sah diterima: %s", isi)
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
			t.Fatalf("health tanpa sasaran diterima: %s", isi)
		}
	}
}

func TestOneshotWithoutScheduleRejectedAndViceVersa(t *testing.T) {
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"type":"oneshot"}}`).Valid() {
		t.Fatal("oneshot tanpa schedule diterima — tak ada yang akan menjalankannya")
	}
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"schedule":{"cron":"* * * * *"}}}`).Valid() {
		t.Fatal("schedule pada service diterima — ia tak akan pernah dipakai")
	}
}

// Sebelum ada penjadwal, isi blok schedule diterima apa adanya tanpa dibaca
// siapa pun — "setiap hari" lolos utuh. Now ia diurai, dan manifest yang
// setelannya tak bisa berlaku ditolak alih-alih diam.
func TestScheduleParsedAndNonsenseRejected(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"*/5 * * * *","overlap":"queue","timeout":"90s"}}}`)
	if !u.Valid() {
		t.Fatalf("jadwal yang sah ditolak: %s", u.Broken)
	}
	if u.Schedule == nil || u.Schedule.Cron == nil {
		t.Fatal("schedule tak terurai jadi jadwal terketik")
	}
	if u.Schedule.Overlap != "queue" || u.Schedule.Tenggat != 90*time.Second {
		t.Fatalf("setelan jadwal tak terbaca: %+v", u.Schedule)
	}

	for _, isi := range []string{
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"setiap hari"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"interval":"60s"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"* * * * *","every":"60s"}}}`,
		`{"slug":"m","daemon":{"program":["x"],"type":"oneshot","schedule":{"cron":"0 0 30 2 *"}}}`,
	} {
		if oneUnit(t, isi).Valid() {
			t.Fatalf("schedule yang tak bisa berlaku diterima: %s", isi)
		}
	}
}

func TestBackoffFactorBelowOneRejected(t *testing.T) {
	// Faktor < 1 membuat jeda MENGECIL tiap percobaan: unit rusak dicoba makin
	// cepat, persis kebalikan dari gunanya.
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"backoff":{"factor":0.5}}}`).Valid() {
		t.Fatal("backoff.factor 0.5 diterima")
	}
}

func TestBadDurationRejectedWithItsValue(t *testing.T) {
	u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"stop_timeout":"selamanya"}}`)
	if u.Valid() {
		t.Fatal("durasi tak sah diterima")
	}
	if !contains(u.Broken, "selamanya") {
		t.Fatalf("pesan tak menyebut nilainya: %q", u.Broken)
	}
}

func TestSelfRequiresRejected(t *testing.T) {
	if oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"requires":["m"]}}`).Valid() {
		t.Fatal("requires ke diri sendiri diterima — ia takkan pernah bisa dimulai")
	}
}

func TestAllErrorsCollectedNotJustTheFirst(t *testing.T) {
	// Menolak pada kesalahan pertama membuat pembetulannya jadi permainan tebak
	// berulang: perbaiki satu, jalankan lagi, ketemu satu lagi.
	u := oneUnit(t, `{"slug":"m","daemon":{"restart":"kadang","type":"aneh","stop_timeout":"lama"}}`)
	for _, potongan := range []string{"program", "kadang", "aneh", "lama"} {
		if !contains(u.Broken, potongan) {
			t.Fatalf("pesan rusak tak menyebut %q: %q", potongan, u.Broken)
		}
	}
}

func TestStopSignalRecognizedWithOrWithoutSIGPrefix(t *testing.T) {
	for _, s := range []string{"INT", "SIGINT", "sigint"} {
		u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"stop_signal":"`+s+`"}}`)
		if !u.Valid() || u.SinyalStop != syscall.SIGINT {
			t.Fatalf("stop_signal %q = %v (sah=%v)", s, u.SinyalStop, u.Valid())
		}
	}
}

func TestLogSizeAcceptsUnitsAndPlainNumbers(t *testing.T) {
	kasus := map[string]int64{`"4KB"`: 4 << 10, `"10MB"`: 10 << 20, `2048`: 2048}
	for tulis, mau := range kasus {
		u := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"log":{"max_size":`+tulis+`}}}`)
		if !u.Valid() || u.Log.UkuranMaks != mau {
			t.Fatalf("max_size %s = %d, mau %d (sah=%v: %s)", tulis, u.Log.UkuranMaks, mau, u.Valid(), u.Broken)
		}
	}
}

func TestFingerprintChangesOnlyForArgvCwdEnv(t *testing.T) {
	// Inilah yang membuat reload tidak merestart tujuh daemon setiap kali
	// seseorang merapikan sebuah manifest.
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
			t.Fatalf("sidik berubah padahal argv/cwd/env tetap — reload akan memutus proses yang sehat:\n%s", isi)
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
			t.Fatalf("sidik TIDAK berubah padahal argv/cwd/env berubah — perubahannya takkan pernah berlaku:\n%s", isi)
		}
	}
}

func TestFingerprintUnaffectedByEnvOrder(t *testing.T) {
	// Peta Go tak berurutan. Fingerprint yang ikut urutan iterasi akan berbeda tiap
	// proses, dan setiap reload merestart segalanya.
	a := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"A":"1","B":"2","C":"3"}}}`)
	for i := 0; i < 50; i++ {
		b := oneUnit(t, `{"slug":"m","daemon":{"program":["x"],"env":{"C":"3","B":"2","A":"1"}}}`)
		if a.Fingerprint() != b.Fingerprint() {
			t.Fatal("sidik berubah antar-perhitungan atas isi yang sama")
		}
	}
}

func TestFingerprintDistinguishesDifferentlyJoinedArgv(t *testing.T) {
	// ["ab","c"] dan ["a","bc"] menghasilkan baris perintah yang berbeda. Fingerprint
	// yang cuma menyambung string akan menganggapnya sama.
	a := oneUnit(t, `{"slug":"m","daemon":{"program":["ab","c"]}}`)
	b := oneUnit(t, `{"slug":"m","daemon":{"program":["a","bc"]}}`)
	if a.Fingerprint() == b.Fingerprint() {
		t.Fatal("argv berbeda menghasilkan sidik sama")
	}
}

func TestBackoffDelayGrowsThenStopsAtMax(t *testing.T) {
	b := Backoff{Min: time.Second, Max: 8 * time.Second, Faktor: 2}
	mau := []time.Duration{1, 2, 4, 8, 8, 8}
	for i, m := range mau {
		if got := b.Delay(i); got != m*time.Second {
			t.Fatalf("Delay(%d) = %v, mau %v", i, got, m*time.Second)
		}
	}
	if got := b.Delay(-3); got != time.Second {
		t.Fatalf("Delay(negatif) = %v, mau minimum", got)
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

// {PORT} dan {SOCKET} harus tergantikan di SEMUA tempat yang menerima token,
// bukan hanya di program. Manifest yang menulis port sekali lalu memakainya di
// argv dan di URL health adalah satu-satunya bentuk yang tak bisa menyimpang
// diam-diam — tiga angka yang ditulis terpisah cepat atau lambat berbeda, dan
// health yang menunjuk port yang salah melaporkan daemon sehat sebagai mati.
func TestPortAndSocketAvailableAsTokens(t *testing.T) {
	u := oneUnit(t, `{"slug":"x","daemon":{
		"port": 3030,
		"socket": "{RUNTIME}/x.sock",
		"program":["{RUNTIME}/xd","-addr","127.0.0.1:{PORT}","--uds","{SOCKET}"],
		"env":{"ALAMAT":"127.0.0.1:{PORT}","SOCK":"{SOCKET}"},
		"health":{"type":"http","url":"http://127.0.0.1:{PORT}/healthz"}}}`)

	if u.Broken != "" {
		t.Fatalf("unit rusak: %s", u.Broken)
	}
	sock := filepath.Join(testRoot, "storage", "daemons", "x") + "/x.sock"
	if u.Port != 3030 || u.Socket != sock {
		t.Fatalf("port/socket = %d / %q, mau 3030 / %q", u.Port, u.Socket, sock)
	}
	mau := []string{filepath.Join(testRoot, "storage", "daemons", "x") + "/xd", "-addr", "127.0.0.1:3030", "--uds", sock}
	for i := range mau {
		if u.Program[i] != mau[i] {
			t.Fatalf("program[%d] = %q, mau %q", i, u.Program[i], mau[i])
		}
	}
	if u.Env["ALAMAT"] != "127.0.0.1:3030" || u.Env["SOCK"] != sock {
		t.Fatalf("env tak tersubstitusi: %v", u.Env)
	}
	if u.Health == nil || u.Health.URL != "http://127.0.0.1:3030/healthz" {
		t.Fatalf("health url = %+v", u.Health)
	}
}

// Manifest yang TIDAK mendeklarasikan port meninggalkan {PORT} apa adanya,
// tidak menggantinya dengan kosong. Argumen "-addr 127.0.0.1:" akan failed
// menyala dengan galat yang tak menyebut manifest sama sekali; "{PORT}" yang
// utuh setidaknya menunjuk sebabnya.
func TestUnknownPortTokenLeftIntact(t *testing.T) {
	u := oneUnit(t, `{"slug":"x","daemon":{"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	if u.Program[2] != "127.0.0.1:{PORT}" {
		t.Fatalf("program[2] = %q, mau tetap 127.0.0.1:{PORT}", u.Program[2])
	}
}

func TestBadPortRejected(t *testing.T) {
	for _, k := range []struct{ nama, isi, pesan string }{
		{"nol", `"port": 0`, "port harus angka >= 1"},
		{"negatif", `"port": -1`, "port harus angka >= 1"},
		{"pecahan", `"port": 30.5`, "port harus bilangan rounded"},
		{"teks", `"port": "3030"`, "port bukan angka"},
		{"di luar jangkauan", `"port": 70000`, "di luar jangkauan"},
	} {
		t.Run(k.nama, func(t *testing.T) {
			u := oneUnit(t, `{"slug":"x","daemon":{`+k.isi+`,"program":["xd"]}}`)
			if u.Valid() {
				t.Fatalf("port %s diterima diam-diam", k.nama)
			}
			if !contains(u.Broken, k.pesan) {
				t.Fatalf("alasan = %q, mau memuat %q", u.Broken, k.pesan)
			}
		})
	}
}

// Port dan socket TIDAK boleh masuk sidik selama tak dipakai di argv:
// mendeklarasikannya adalah metadata, dan metadata yang merestart proses
// membuat menambahkan satu baris ke manifest jadi tindakan yang memutus layanan.
func TestPortAndSocketOutsideFingerprintWhileUnusedInArgv(t *testing.T) {
	tanpa := oneUnit(t, `{"slug":"x","daemon":{"program":["xd","-addr","127.0.0.1:3030"]}}`)
	dengan := oneUnit(t, `{"slug":"x","daemon":{"port":3030,"socket":"/tmp/x.sock","program":["xd","-addr","127.0.0.1:3030"]}}`)
	if tanpa.Fingerprint() != dengan.Fingerprint() {
		t.Fatalf("sidik berubah hanya karena port/socket dideklarasikan — menambah metadata akan merestart daemon")
	}
}

// Dan sebaliknya: begitu {PORT} DIPAKAI di argv, mengubah portnya memang harus
// merestart. Kalau tidak, nilai barunya tak pernah berlaku.
func TestPortUsedInArgvChangesFingerprint(t *testing.T) {
	a := oneUnit(t, `{"slug":"x","daemon":{"port":3030,"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	b := oneUnit(t, `{"slug":"x","daemon":{"port":3031,"program":["xd","-addr","127.0.0.1:{PORT}"]}}`)
	if a.Fingerprint() == b.Fingerprint() {
		t.Fatalf("sidik sama padahal port yang dipakai argv berubah — perubahannya tak akan pernah berlaku")
	}
}

// Menokenkan manifest yang argv akhirnya sama TIDAK boleh merestart apa pun.
// Inilah yang membuat kerapian di B1 bisa dikerjakan tanpa memutus tujuh daemon.
func TestTokenizingManifestDoesNotChangeFingerprint(t *testing.T) {
	harfiah := oneUnit(t, `{"slug":"x","daemon":{
		"program":["xd","-addr","127.0.0.1:3030"],
		"health":"http://127.0.0.1:3030/healthz"}}`)
	bertoken := oneUnit(t, `{"slug":"x","daemon":{
		"port":3030,
		"program":["xd","-addr","127.0.0.1:{PORT}"],
		"health":"http://127.0.0.1:{PORT}/healthz"}}`)
	if harfiah.Fingerprint() != bertoken.Fingerprint() {
		t.Fatalf("sidik berubah oleh penokenan yang argv-nya identik")
	}
	if harfiah.Health.URL != bertoken.Health.URL {
		t.Fatalf("health url berbeda: %q vs %q", harfiah.Health.URL, bertoken.Health.URL)
	}
}

// DaemonSource punya tiga cabang, dan yang salah cabang tak berteriak: build
// running di folder yang salah, atau cwd menunjuk direktori yang tak ada. PHP
// (DaemonManager::sourceFor) harus menjawab sama persis untuk ketiganya.
func TestDaemonSourcePerBranch(t *testing.T) {
	kasus := []struct {
		nama, manifest, slug, mau string
	}{
		{"core pakai folder manifestnya sendiri",
			"/repo/daemons/p2p/manifest.json", "p2p", "/repo/daemons/p2p"},
		{"plugin bersarang per slug daemon",
			"/repo/plugins/DCode/manifest.json", "dcode-agent", "/repo/plugins/DCode/daemon/dcode-agent"},
		{"widget bersarang per slug daemon",
			"/repo/widgets/Metrics/manifest.json", "metrics", "/repo/widgets/Metrics/daemon/metrics"},
		{"dropin units.d tetap di daemons/{slug}",
			"/repo/daemons/drunner/units.d/x.json", "x", "/repo/daemons/x"},
	}

	for _, k := range kasus {
		if got := DaemonSource(testRoot, k.manifest, k.slug); got != filepath.FromSlash(k.mau) {
			t.Errorf("%s: DaemonSource = %q, mau %q", k.nama, got, k.mau)
		}
	}
}

// Dua daemon dari SATU manifest paket harus punya source yang berbeda. Kalau
// keduanya jatuh ke folder yang sama, build kedua menimpa artefak build pertama
// dan yang kalah cuma terlihat sebagai daemon yang "tak menyala".
func TestTwoDaemonsOnePackageHaveDifferentSources(t *testing.T) {
	us := FromManifest(testRoot, "/repo/plugins/DCode/manifest.json", AsalPlugin,
		[]byte(`{"slug":"dcode","daemon":{"name":"termd","program":["a"],"cwd":"{SOURCE}"},
		         "daemons":[{"name":"dcode-agent","program":["b"],"cwd":"{SOURCE}"}]}`))
	if len(us) != 2 {
		t.Fatalf("mau 2 unit, dapat %d", len(us))
	}
	if us[0].Cwd == us[1].Cwd {
		t.Fatalf("kedua daemon berbagi source %q", us[0].Cwd)
	}
}
