package jadwal

import (
	"strings"
	"testing"
	"time"
)

// BATAS YANG DINYATAKAN. Yang diuji di sini cuma keputusan murni: kapan sebuah
// jadwal menyala. Bahwa unit yang menyala benar-benar dijalankan, bahwa run
// yang buntu dibunuh beserta anaknya, dan bahwa unit yang dihentikan operator
// tidak dijadwalkan — semuanya dibuktikan fixture/jadwal-proof.sh.
//
// Sebaliknya, penekanan tick yang tertinggal (TestLanjut…) HANYA bisa dibuktikan
// di sini: skrip tak punya cara membuat mesin tidur, dan `kill -STOP` memajukan
// jam dinding sehingga ia bukan tiruannya.

func waktu(t *testing.T, s string) time.Time {
	t.Helper()
	w, err := time.ParseInLocation("2006-01-02 15:04:05", s, time.UTC)
	if err != nil {
		t.Fatalf("waktu uji %q tak terbaca: %v", s, err)
	}
	return w
}

func cron(t *testing.T, s string) Cron {
	t.Helper()
	c, err := UraiCron(s)
	if err != nil {
		t.Fatalf("UraiCron(%q) gagal: %v", s, err)
	}
	return c
}

func berikut(t *testing.T, ekspresi, dari string) string {
	t.Helper()
	n := cron(t, ekspresi).Berikut(waktu(t, dari))
	if n.IsZero() {
		return "(tak pernah)"
	}
	return n.Format("2006-01-02 15:04:05")
}

func TestBerikutMelintasiBatas(t *testing.T) {
	kasus := []struct{ ekspresi, dari, mau string }{
		{"*/5 * * * *", "2026-03-01 10:02:30", "2026-03-01 10:05:00"},
		// Detik dibuang: nyala jatuh tepat di detik nol, tidak menggeser
		// sedikit demi sedikit tiap putaran.
		{"* * * * *", "2026-03-01 10:02:59", "2026-03-01 10:03:00"},
		{"0 * * * *", "2026-03-01 10:00:00", "2026-03-01 11:00:00"},
		{"30 2 * * *", "2026-03-01 03:00:00", "2026-03-02 02:30:00"},
		{"0 0 1 * *", "2026-03-15 12:00:00", "2026-04-01 00:00:00"},
		{"0 0 1 1 *", "2026-06-01 00:00:00", "2027-01-01 00:00:00"},
		// 29 Februari: dilewati tiga tahun, lalu menyala di tahun kabisat.
		{"0 0 29 2 *", "2026-03-01 00:00:00", "2028-02-29 00:00:00"},
		{"0 9 * * 1", "2026-03-01 00:00:00", "2026-03-02 09:00:00"}, // Senin
		{"15,45 * * * *", "2026-03-01 10:20:00", "2026-03-01 10:45:00"},
		{"0 8-10 * * *", "2026-03-01 10:30:00", "2026-03-02 08:00:00"},
		{"0 0 * * 0", "2026-03-02 00:00:00", "2026-03-08 00:00:00"}, // Minggu
		{"0 0 * * 7", "2026-03-02 00:00:00", "2026-03-08 00:00:00"}, // 7 == Minggu
	}
	for _, k := range kasus {
		if dapat := berikut(t, k.ekspresi, k.dari); dapat != k.mau {
			t.Errorf("Berikut(%q, %s) = %s, mau %s", k.ekspresi, k.dari, dapat, k.mau)
		}
	}
}

// Aturan Vixie: tanggal dan hari-pekan yang sama-sama dibatasi di-OR, bukan
// di-AND. Diuji KEDUA arah — "0 0 13 * 5" harus menyala di tanggal 13 yang
// bukan Jumat, dan di Jumat yang bukan tanggal 13. Kalau ia di-AND, hanya satu
// dari dua tuntutan ini yang merah, jadi keduanya perlu ada.
func TestVixieTanggalAtauHariPekan(t *testing.T) {
	// 2026-03-13 adalah Jumat; 2026-04-13 adalah Senin.
	if dapat := berikut(t, "0 0 13 * 5", "2026-04-01 00:00:00"); dapat != "2026-04-03 00:00:00" {
		t.Errorf("Jumat yang bukan tanggal 13 harus menyala, dapat %s", dapat)
	}
	if dapat := berikut(t, "0 0 13 * 5", "2026-04-11 00:00:00"); dapat != "2026-04-13 00:00:00" {
		t.Errorf("tanggal 13 yang bukan Jumat harus menyala, dapat %s", dapat)
	}
	// Kontrol: kalau HANYA satu yang dibatasi, tak ada OR — yang dibatasi
	// itulah satu-satunya yang berlaku.
	if dapat := berikut(t, "0 0 13 * *", "2026-04-01 00:00:00"); dapat != "2026-04-13 00:00:00" {
		t.Errorf("tanggal saja: %s", dapat)
	}
	if dapat := berikut(t, "0 0 * * 5", "2026-04-11 00:00:00"); dapat != "2026-04-17 00:00:00" {
		t.Errorf("hari-pekan saja: %s", dapat)
	}
}

func TestUraiCronMenolak(t *testing.T) {
	kasus := []struct{ ekspresi, potongan string }{
		{"* * * *", "butuh 5 field"},
		{"* * * * * *", "butuh 5 field"},
		{"60 * * * *", "di luar jangkauan"},
		{"* 24 * * *", "di luar jangkauan"},
		{"* * 0 * *", "di luar jangkauan"},
		{"* * * 13 *", "di luar jangkauan"},
		{"* * * * 8", "di luar jangkauan"},
		{"* * * JAN *", "bukan angka"},
		{"0 0 * * MON", "bukan angka"},
		{"*/0 * * * *", "langkah"},
		{"10-5 * * * *", "terbalik"},
		{"@daily", "butuh 5 field"},
	}
	for _, k := range kasus {
		_, err := UraiCron(k.ekspresi)
		if err == nil {
			t.Errorf("UraiCron(%q) diterima — seharusnya ditolak", k.ekspresi)
			continue
		}
		if !strings.Contains(err.Error(), k.potongan) {
			t.Errorf("UraiCron(%q) galatnya %q, mau memuat %q", k.ekspresi, err, k.potongan)
		}
	}
}

// Ekspresi yang sah secara sintaks tapi tak pernah menyala harus ditolak SAAT
// URAI. Kalau tidak, unitnya berstatus terjadwal selamanya tanpa satu galat pun
// — dan itu persis bentuk kegagalan yang paling sulit dilihat di paket ini.
func TestJadwalYangTakPernahMenyalaDitolak(t *testing.T) {
	_, err := Urai(map[string]any{"cron": "0 0 30 2 *"})
	if err == nil {
		t.Fatal("30 Februari diterima — unitnya akan diam selamanya tanpa sebab")
	}
	if !strings.Contains(err.Error(), "tak pernah menyala") {
		t.Fatalf("galatnya %q tak menyebutkan sebabnya", err)
	}
	// Kontrol: 29 Februari NYATA ada, cuma jarang. Ia harus diterima.
	if _, err := Urai(map[string]any{"cron": "0 0 29 2 *"}); err != nil {
		t.Fatalf("29 Februari ditolak: %v", err)
	}
}

func TestUraiMenolakBlokYangTakBisaBerlaku(t *testing.T) {
	kasus := []struct {
		nama     string
		blok     map[string]any
		potongan string
	}{
		{"cron dan every bersamaan", map[string]any{"cron": "* * * * *", "every": "60s"}, "ditulis bersamaan"},
		{"tanpa keduanya", map[string]any{"overlap": "skip"}, "tak ada yang menentukan"},
		{"kunci asing", map[string]any{"every": "60s", "interval": "30s"}, "tak dikenal"},
		{"overlap ngawur", map[string]any{"every": "60s", "overlap": "kadang"}, "tak dikenal"},
		{"every bukan durasi", map[string]any{"every": "setiap hari"}, "bukan durasi"},
		{"every terlalu rapat", map[string]any{"every": "100ms"}, "lebih rapat"},
		{"timeout nol", map[string]any{"every": "60s", "timeout": "0s"}, "lebih dari nol"},
	}
	for _, k := range kasus {
		_, err := Urai(k.blok)
		if err == nil {
			t.Errorf("%s: diterima — seharusnya ditolak", k.nama)
			continue
		}
		if !strings.Contains(err.Error(), k.potongan) {
			t.Errorf("%s: galatnya %q, mau memuat %q", k.nama, err, k.potongan)
		}
	}
}

func TestUraiBawaan(t *testing.T) {
	j, err := Urai(map[string]any{"every": "60s"})
	if err != nil {
		t.Fatalf("blok minimal ditolak: %v", err)
	}
	if j.Overlap != OverlapSkip {
		t.Errorf("overlap bawaan = %q, mau skip", j.Overlap)
	}
	if j.Tenggat != TenggatBawaan {
		t.Errorf("tenggat bawaan = %s, mau %s", j.Tenggat, TenggatBawaan)
	}
	if j.Setiap != time.Minute {
		t.Errorf("setiap = %s, mau 1m", j.Setiap)
	}
}

// INI YANG TAK BISA DIBUKTIKAN SKRIP MANA PUN. Mesin yang tidur delapan jam
// meninggalkan jadwal "every: 60s" tertinggal 480 tick. Yang benar: satu run,
// lalu jadwalnya disetel ulang ke DEPAN. Yang salah — menghitung dari jadwal
// lama — menyalakannya 480 kali beruntun, dan tak satu pun dari 480 itu
// menghasilkan galat.
func TestLanjutMenekanTickYangTertinggal(t *testing.T) {
	j, err := Urai(map[string]any{"every": "60s"})
	if err != nil {
		t.Fatal(err)
	}
	sekarang := waktu(t, "2026-03-01 08:00:00")
	tertinggal := sekarang.Add(-8 * time.Hour)

	jalankan, baru := Lanjut(sekarang, tertinggal, j)
	if !jalankan {
		t.Fatal("jadwal yang sudah lewat 8 jam tidak dijalankan sama sekali")
	}
	if !baru.After(sekarang) {
		t.Fatalf("jadwal berikutnya %s tidak di depan %s — tick berikutnya akan menyala lagi seketika, dan begitu seterusnya",
			baru, sekarang)
	}
	if selisih := baru.Sub(sekarang); selisih != time.Minute {
		t.Fatalf("jadwal berikutnya %s sesudah sekarang, mau tepat 1m — ia harus dihitung dari SEKARANG, bukan dari jadwal yang terlewat",
			selisih)
	}

	// Hitung berapa kali ia akan menyala kalau tick berjalan tanpa waktu maju.
	// Jawabannya harus satu. Implementasi yang menghitung dari jadwal lama
	// menghasilkan 480 di sini.
	n := 0
	b := tertinggal
	for i := 0; i < 1000; i++ {
		jalan, bb := Lanjut(sekarang, b, j)
		b = bb
		if jalan {
			n++
			continue
		}
		break
	}
	if n != 1 {
		t.Fatalf("tick yang tertinggal menyala %d kali dalam satu saat yang sama, mau 1", n)
	}
}

func TestLanjutBelumWaktunya(t *testing.T) {
	j, _ := Urai(map[string]any{"every": "60s"})
	sekarang := waktu(t, "2026-03-01 08:00:00")
	nanti := sekarang.Add(30 * time.Second)

	jalankan, baru := Lanjut(sekarang, nanti, j)
	if jalankan {
		t.Fatal("menyala sebelum waktunya")
	}
	if !baru.Equal(nanti) {
		t.Fatalf("jadwal bergeser jadi %s padahal belum menyala — jadwal yang bergeser tiap tick tak pernah tercapai", baru)
	}
}

// Unit yang baru didaftarkan (berikut = zero) TIDAK menyala saat itu juga.
// Kalau ia menyala, tiap restart runner memicu gelombang run yang tak pernah
// diminta siapa pun — dan runner direstart tiap kali binernya dibangun ulang.
func TestPendaftaranTakMenyalakanSeketika(t *testing.T) {
	j, _ := Urai(map[string]any{"every": "60s"})
	sekarang := waktu(t, "2026-03-01 08:00:00")

	jalankan, baru := Lanjut(sekarang, time.Time{}, j)
	if jalankan {
		t.Fatal("unit menyala pada saat didaftarkan")
	}
	if !baru.After(sekarang) {
		t.Fatalf("jadwal pertama %s tidak di depan %s", baru, sekarang)
	}
}

func TestJarak(t *testing.T) {
	j, _ := Urai(map[string]any{"every": "5m"})
	if d := j.Jarak(waktu(t, "2026-03-01 08:00:00")); d != 5*time.Minute {
		t.Errorf("jarak every = %s, mau 5m", d)
	}
	c, _ := Urai(map[string]any{"cron": "*/10 * * * *"})
	if d := c.Jarak(waktu(t, "2026-03-01 08:00:00")); d != 10*time.Minute {
		t.Errorf("jarak cron = %s, mau 10m", d)
	}
}

// String dipakai temu.Cap. Cap yang goyah membuat tiap pemindaian terlihat
// seperti perubahan manifest; cap yang tak berubah saat jadwalnya berubah
// membuat jadwal baru tak pernah terpasang.
func TestStringStabilDanPeka(t *testing.T) {
	a, _ := Urai(map[string]any{"cron": "*/5 * * * *", "overlap": "skip", "timeout": "5m"})
	for i := 0; i < 50; i++ {
		b, _ := Urai(map[string]any{"timeout": "5m", "overlap": "skip", "cron": "*/5 * * * *"})
		if a.String() != b.String() {
			t.Fatalf("String() goyah: %q vs %q", a.String(), b.String())
		}
	}
	c, _ := Urai(map[string]any{"cron": "*/5 * * * *", "overlap": "queue", "timeout": "5m"})
	if a.String() == c.String() {
		t.Fatal("overlap berubah tapi String() sama — jadwal barunya tak akan pernah terpasang")
	}
	d, _ := Urai(map[string]any{"cron": "*/6 * * * *", "overlap": "skip", "timeout": "5m"})
	if a.String() == d.String() {
		t.Fatal("ekspresi cron berubah tapi String() sama")
	}
}
