// Package unit memodelkan satu hal yang dijalankan runner, dan menerjemahkan
// blok manifest jadi model itu.
//
// BATAS YANG DINYATAKAN: paket ini tidak membaca filesystem selain untuk
// menyubstitusi token menjadi path absolut. Ia tidak memeriksa apakah program
// yang disebut benar-benar ada, tidak menjalankan apa pun, dan tidak tahu
// apakah unit sedang hidup.
package unit

import (
	"drunnerd/jadwal"

	"fmt"
	"syscall"
	"time"
)

// Asal menyatakan dari mana sebuah unit ditemukan. Dipakai untuk pelaporan;
// TIDAK dipakai untuk memutuskan perilaku apa pun — DaemonManager PHP juga
// tak pernah membaca `kind`, dan "core tak bisa dicopot" di sana adalah sifat
// emergen dari lokasi glob, bukan aturan kode.
type Asal string

const (
	AsalCore    Asal = "core"    // daemons/*/manifest.json
	AsalPlugin  Asal = "plugin"  // plugins/*/manifest.json
	AsalWidget  Asal = "widget"  // widgets/*/manifest.json
	AsalRepo    Asal = "repo"    // daemons/drunner/units.d/*.json
	AsalRuntime Asal = "runtime" // storage/daemons/drunner/units.d/*.json
)

type Tipe string

const (
	TipeService Tipe = "service"
	TipeOneshot Tipe = "oneshot" // dijalankan menurut schedule, bukan diawasi terus-menerus
)

type Restart string

const (
	RestartSelalu    Restart = "always"
	RestartSaatGagal Restart = "on-failure"
	RestartTidak     Restart = "never"
)

type Backoff struct {
	Min    time.Duration
	Max    time.Duration
	Faktor float64
}

// Jeda mengembalikan lama tunggu sebelum percobaan ke-n (n dimulai dari 0 untuk
// restart pertama). Dipisah jadi fungsi murni supaya ada ujinya — aritmetika
// yang hidup di dalam loop supervisor tak pernah bisa dibuktikan sendirian.
func (b Backoff) Jeda(percobaan int) time.Duration {
	if percobaan < 0 {
		percobaan = 0
	}
	d := float64(b.Min)
	for i := 0; i < percobaan; i++ {
		d *= b.Faktor
		if d >= float64(b.Max) {
			return b.Max
		}
	}
	if d >= float64(b.Max) {
		return b.Max
	}
	return time.Duration(d)
}

type CrashLoop struct {
	Restart int           // berapa restart
	Jendela time.Duration // dalam berapa lama
}

type JenisSehat string

const (
	SehatHTTP JenisSehat = "http"
	SehatTCP  JenisSehat = "tcp"
	SehatUnix JenisSehat = "unix"
	SehatExec JenisSehat = "exec"
)

type SaatGagal string

const (
	GagalRestart SaatGagal = "restart"
	GagalLapor   SaatGagal = "report"
)

type Sehat struct {
	Jenis     JenisSehat
	URL       string   // http
	Alamat    string   // tcp host:port / unix path
	Perintah  []string // exec
	Interval  time.Duration
	Tenggat   time.Duration
	Tenggang  time.Duration // grace: sejak proses menyala, kegagalan diabaikan
	SaatGagal SaatGagal
	Ambang    int // berapa kegagalan BERTURUT-TURUT sebelum ditindak
}

type Log struct {
	UkuranMaks int64 // byte
	Simpan     int   // berapa berkas rotasi dipertahankan
}

// Unit adalah satu hal yang dijalankan runner. Field-nya sudah tersubstitusi
// token dan sudah bernilai bawaan — pembacanya tak perlu tahu bentuk manifest.
type Unit struct {
	Slug         string
	Asal         Asal
	PathManifest string

	Nama    string // daemon.name — informatif saja; slug TIDAK berasal dari sini
	Runtime string // go/rust/python — informatif saja

	Build   []string
	Ready   string
	Program []string
	Cwd     string
	Env     map[string]string

	// Port dan Socket adalah DEKLARASI, bukan pengikat: runner tak membuka
	// keduanya dan tak memaksa unit memakainya. Gunanya dua — `doctor` memeriksa
	// tabrakan dari angka yang dideklarasikan alih-alih menebaknya dari argv, dan
	// keduanya tersedia sebagai token {PORT}/{SOCKET} sehingga satu nilai bisa
	// dipakai ulang di program, env, dan health tanpa ditulis berkali-kali.
	//
	// Keduanya di luar Sidik(): mengubahnya tanpa memakainya di argv tidak
	// mengubah proses, jadi tak ada yang perlu direstart.
	Port   int
	Socket string

	Tipe        Tipe
	Aktif       bool
	Restart     Restart
	Backoff     Backoff
	CrashLoop   CrashLoop
	Butuh       []string
	SinyalStop  syscall.Signal
	TenggatStop time.Duration
	Sehat       *Sehat
	Log         Log

	// Jadwal hanya terisi untuk TipeOneshot, dan sebaliknya: unit oneshot
	// tanpa jadwal ditolak. Ia di luar Sidik() — mengubah jadwal tak mengubah
	// proses, jadi tak ada yang perlu dijalankan ulang karenanya.
	Jadwal *jadwal.Jadwal

	// Rusak berisi alasan unit tak layak jalan. Unit rusak TETAP ada di daftar
	// dan tetap dilaporkan — ia tak pernah lenyap diam-diam, karena unit yang
	// hilang dari daftar tak bisa dibedakan dari unit yang tak pernah ada.
	Rusak string
}

func (u Unit) Sah() bool { return u.Rusak == "" }

func (u Unit) String() string {
	if u.Rusak != "" {
		return fmt.Sprintf("%s (rusak: %s)", u.Slug, u.Rusak)
	}
	return u.Slug
}
