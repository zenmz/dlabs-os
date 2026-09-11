// Package jadwal memutuskan KAPAN sebuah unit oneshot harus dijalankan.
//
// KENAPA PAKET SENDIRI, TERPISAH DARI awasi. Seluruh keputusan di sini adalah
// fungsi murni — tanpa jam, tanpa proses, tanpa berkas — mengikuti preseden
// sehat/lompat.go. Yang tersisa di awasi.Penjadwal cuma pengambilan waktu dan
// penyambungan, karena bagian yang tak bisa diuji harus setipis mungkin.
//
// Dan satu bagian di sini memang TIDAK BISA dibuktikan skrip mana pun di mesin
// ini: penekanan tick yang tertinggal selama mesin tidur (lihat Lanjut). Skrip
// hanya bisa membekukan proses, dan proses yang dibekukan tak membekukan jam
// dinding — jadi satu-satunya tempat perilaku itu bisa dinyatakan benar adalah
// `go test` atas fungsi yang menerima waktunya sebagai argumen.
package jadwal

import (
	"fmt"
	"sort"
	"strings"
	"time"
)

type Overlap string

const (
	OverlapSkip    Overlap = "skip"  // bawaan
	OverlapAntre   Overlap = "queue" // paling banyak satu yang mengantre
	OverlapParalel Overlap = "parallel"
	TenggatBawaan          = time.Hour
)

// epokUji adalah titik tolak tetap untuk memeriksa apakah sebuah ekspresi cron
// pernah menyala sama sekali. Tetap, bukan time.Now(), supaya manifest yang
// sama diterima atau ditolak dengan cara yang sama di hari apa pun.
var epokUji = time.Date(2000, 1, 1, 0, 0, 0, 0, time.UTC)

// Jadwal adalah bentuk terurai blok "schedule" sebuah manifest. Tepat satu dari
// Cron dan Setiap terisi — menerima keduanya berarti salah satunya tak akan
// pernah dipakai, dan tak ada pembaca yang bisa menebak yang mana.
type Jadwal struct {
	Cron    *Cron
	Setiap  time.Duration
	Overlap Overlap
	Tenggat time.Duration
}

// Urai membaca blok schedule. Berbeda dari sisa parser manifest yang longgar,
// di sini kunci yang tak dikenal DITOLAK: sebelum ada penjadwal, seluruh isi
// blok ini diterima apa adanya tanpa dibaca siapa pun, dan orang yang menulis
// "interval" alih-alih "every" berhak tahu bahwa setelannya tak berlaku.
func Urai(m map[string]any) (Jadwal, error) {
	j := Jadwal{Overlap: OverlapSkip, Tenggat: TenggatBawaan}

	dikenal := map[string]bool{"cron": true, "every": true, "overlap": true, "timeout": true}
	var asing []string
	for k := range m {
		if !dikenal[k] {
			asing = append(asing, k)
		}
	}
	if len(asing) > 0 {
		sort.Strings(asing)
		return j, fmt.Errorf("schedule memuat kunci yang tak dikenal: %s (yang dikenal: cron, every, overlap, timeout)",
			strings.Join(asing, ", "))
	}

	_, adaCron := m["cron"]
	_, adaSetiap := m["every"]
	switch {
	case adaCron && adaSetiap:
		return j, fmt.Errorf("schedule.cron dan schedule.every ditulis bersamaan — salah satunya pasti tak dipakai")
	case !adaCron && !adaSetiap:
		return j, fmt.Errorf("schedule tanpa cron maupun every — tak ada yang menentukan kapan ia jalan")
	case adaCron:
		s, _ := m["cron"].(string)
		if strings.TrimSpace(s) == "" {
			return j, fmt.Errorf("schedule.cron harus string ekspresi cron 5 field")
		}
		c, err := UraiCron(s)
		if err != nil {
			return j, fmt.Errorf("schedule.cron: %w", err)
		}
		// Ekspresi yang sah secara sintaks tapi tak pernah menyala ("0 0 30 2 *")
		// ditolak DI SINI. Dibiarkan lolos, unitnya berstatus terjadwal
		// selamanya, tak menjalankan apa pun, dan tak menimbulkan satu galat
		// pun — yang menulisnya berhak mengira jadwalnya berlaku.
		if c.Berikut(epokUji).IsZero() {
			return j, fmt.Errorf("schedule.cron %q tak pernah menyala — tak ada tanggal yang memenuhinya", c.String())
		}
		j.Cron = &c
	default:
		s, _ := m["every"].(string)
		d, err := time.ParseDuration(strings.TrimSpace(s))
		if err != nil {
			return j, fmt.Errorf("schedule.every %q bukan durasi yang sah (mis. \"60s\", \"5m\")", s)
		}
		// Batas bawah = jeda tick penjadwal. Di bawah itu ia tak bisa ditepati,
		// dan jadwal yang tak bisa ditepati lebih baik ditolak daripada
		// dijalankan sesukanya lalu dikira berlaku.
		if d < time.Second {
			return j, fmt.Errorf("schedule.every %s lebih rapat dari satu detik — penjadwal berdetak tiap detik", d)
		}
		j.Setiap = d
	}

	if v, ada := m["overlap"]; ada {
		s, _ := v.(string)
		switch Overlap(s) {
		case OverlapSkip, OverlapAntre, OverlapParalel:
			j.Overlap = Overlap(s)
		default:
			return j, fmt.Errorf("schedule.overlap %q tak dikenal (skip|queue|parallel)", s)
		}
	}

	if v, ada := m["timeout"]; ada {
		s, _ := v.(string)
		d, err := time.ParseDuration(strings.TrimSpace(s))
		if err != nil {
			return j, fmt.Errorf("schedule.timeout %q bukan durasi yang sah", s)
		}
		if d <= 0 {
			return j, fmt.Errorf("schedule.timeout harus lebih dari nol")
		}
		j.Tenggat = d
	}

	return j, nil
}

// Berikut mengembalikan saat menyala pertama yang JAUH-nya di atas sesudah.
// Zero berarti tak pernah menyala lagi; itu hanya mungkin untuk ekspresi cron
// yang mustahil, dan Urai sudah menolaknya lebih dulu.
func (j Jadwal) Berikut(sesudah time.Time) time.Time {
	if j.Cron != nil {
		return j.Cron.Berikut(sesudah)
	}
	if j.Setiap > 0 {
		return sesudah.Add(j.Setiap)
	}
	return time.Time{}
}

// Jarak adalah perkiraan jarak antar-nyala, dipakai doctor untuk menemukan
// kombinasi tenggat/overlap yang dijamin melewatkan run. Untuk cron ia diukur
// dari dua nyala berikutnya, jadi ia perkiraan — ekspresi yang jaraknya tak
// tetap (mis. "0 9 * * 1-5") melaporkan jarak yang berlaku saat itu saja.
func (j Jadwal) Jarak(sejak time.Time) time.Duration {
	if j.Setiap > 0 {
		return j.Setiap
	}
	a := j.Berikut(sejak)
	if a.IsZero() {
		return 0
	}
	b := j.Berikut(a)
	if b.IsZero() {
		return 0
	}
	return b.Sub(a)
}

func (j Jadwal) String() string {
	var kapan string
	switch {
	case j.Cron != nil:
		kapan = "cron " + j.Cron.String()
	case j.Setiap > 0:
		kapan = "tiap " + j.Setiap.String()
	default:
		kapan = "?"
	}
	return fmt.Sprintf("%s, overlap=%s, tenggat=%s", kapan, j.Overlap, j.Tenggat)
}

// Lanjut menjawab dua hal sekaligus: apakah tick ini menyalakan unit, dan kapan
// nyala berikutnya dijadwalkan.
//
// SATU ATURAN YANG MENENTUKAN SELURUHNYA: nyala berikutnya dihitung dari
// SEKARANG, bukan dari jadwal yang terlewat. Mesin yang tidur delapan jam
// membuat unit "every: 60s" tertinggal 480 tick; menghitung dari jadwal lama
// menyalakannya 480 kali beruntun saat bangun — dan itu bukan mengejar
// ketertinggalan, itu badai yang tak pernah diminta siapa pun. Yang terlewat
// dijalankan SEKALI, lalu jadwalnya disetel ulang ke depan.
//
// Ini tak bisa dibuktikan skrip: `kill -STOP` membekukan proses tanpa
// membekukan jam dinding, dan mesin ini tak bisa disuruh tidur di tengah uji.
// Karena itu waktunya masuk sebagai argumen, dan pembuktiannya di go test.
func Lanjut(sekarang, berikut time.Time, j Jadwal) (bool, time.Time) {
	if berikut.IsZero() {
		return false, j.Berikut(sekarang)
	}
	if sekarang.Before(berikut) {
		return false, berikut
	}
	return true, j.Berikut(sekarang)
}
