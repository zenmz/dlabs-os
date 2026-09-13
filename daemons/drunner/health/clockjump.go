package health

import (
	"fmt"
	"time"
)

// KENAPA BERKAS INI TERPISAH DARI pengawas.go. Seluruh keputusan "apakah unit
// ini pantas dibunuh" ada di sini sebagai fungsi murni — tanpa jam, tanpa
// proses, tanpa berkas — supaya ia bisa diuji `go test`. Yang tersisa di
// `awasi.watchHealth` cuma pengambilan clock dan penyambungan; bagian yang tak
// punya uji dibuat setipis mungkin.
//
// SEJARAH YANG MELAHIRKANNYA: sebelum ini satu probe failed langsung membunuh
// unit. `metrics` — satu-satunya unit yang dipegang runner — direstart 23 kali
// dalam 24 jam, semuanya bersebab "context deadline exceeded" atas endpoint
// yang menjawab dalam 0,5 ms. Gap antar-restart-nya sepanjang mesin tidur
// semalam.

// Delay adalah DUA pengukuran JAM DINDING (time.Now().Round(0) — pembacaan
// monotonik dilucuti di kedua ujungnya). Jam dinding dipakai karena ia satu-
// satunya yang tetap maju saat prosesnya sendiri dibekukan.
type Delay struct {
	AntarProbe time.Duration // awal probe sebelumnya -> awal probe ini; 0 = belum ada pembanding
	LamaProbe  time.Duration // awal -> akhir probe ini
}

// Jumped menjawab: apakah jarak yang terukur ini mustahil dihasilkan proses
// yang berjalan normalized?
//
// YANG SENGAJA TIDAK DIPAKAI: divergensi jam dinding vs jam monotonik. Di bawah
// `kill -STOP` kedua jam sama-sama maju (selisih nol); di bawah sleep macOS
// mach_absolute_time berhenti sementara jam dinding running. Predikat yang
// bersandar pada divergensi karena itu tak bisa dibuktikan skrip mana pun di
// mesin ini — ia akan merah atas kode yang benar, dan godaan berikutnya adalah
// melemahkan skripnya. Predikat "jarak jam dinding jauh melebihi jadwal"
// menyala pada KEDUA kasus.
func Jumped(j Delay, interval, tenggat time.Duration) (bool, string) {
	toleransi := interval
	if toleransi < 2*time.Second {
		toleransi = 2 * time.Second
	}

	if batas := interval + tenggat + toleransi; j.AntarProbe > batas {
		return true, fmt.Sprintf("jarak antar-probe %s (jadwal %s, batas %s)",
			rounded(j.AntarProbe), rounded(interval), rounded(batas))
	}
	// Beku DI TENGAH request: jaraknya normalized, tapi probe-nya sendiri berumur
	// berjam-jam. Ini bentuk yang paling cocok dengan galat produksi
	// "context deadline exceeded" — tenggatnya blong justru karena mesin diam.
	if batas := tenggat + toleransi; j.LamaProbe > batas {
		return true, fmt.Sprintf("satu probe berlangsung %s (tenggat %s, batas %s)",
			rounded(j.LamaProbe), rounded(tenggat), rounded(batas))
	}
	// Jam dinding dimundurkan (koreksi NTP saat bangun). Tak bisa dibedakan
	// dari beku, dan tindakan amannya sama.
	if j.AntarProbe < -toleransi {
		return true, fmt.Sprintf("jam dinding mundur %s", rounded(-j.AntarProbe))
	}
	return false, ""
}

type Action int

const (
	AksiSehat      Action = iota // probe berhasil
	AksiBelumCukup               // failed, tapi belum menyentuh ambang
	AksiTindak                   // failed berturut-turut sampai ambang
	AksiAbaikan                  // hasilnya tak sah: proses/mesin baru saja beku
)

// Scorer menyimpan panjang rentetan kegagalan berturut-turut. Satu penilai per
// penjalanan proses; ia mati bersama goroutine health-nya.
type Scorer struct {
	Interval time.Duration
	Tenggat  time.Duration
	Ambang   int

	berturut int
}

// Value mengembalikan aksi, panjang rentetan sesudah probe ini, dan alasan yang
// bisa dibaca manusia (kosong kalau tak ada yang perlu dijelaskan).
//
// Order tiga cabangnya adalah bagian dari kontrak:
//
//  1. Keberhasilan tak pernah dibuang, bahkan saat jaraknya melompat. Lompatan
//     clock bisa mengarang KEGAGALAN; ia tak bisa mengarang keberhasilan.
//  2. Kegagalan yang jaraknya melompat dibuang dan rentetannya dinolkan.
//  3. Sisanya menumpuk sampai ambang.
func (p *Scorer) Value(failed bool, j Delay) (Action, int, string) {
	if !failed {
		p.berturut = 0
		return AksiSehat, 0, ""
	}

	if lompat, sebab := Jumped(j, p.Interval, p.Tenggat); lompat {
		p.berturut = 0
		return AksiAbaikan, 0, sebab
	}

	p.berturut++
	// Ambang < 1 diperlakukan 1: failed ke arah perilaku lama (bertindak atas
	// satu kegagalan), bukan ke arah "tak pernah bertindak". Yang menjaga agar
	// nol tak pernah sampai ke sini adalah default di unit.readHealth — dan itu
	// dikunci uji, karena kelalaian di sana membangkitkan bug lamanya tanpa
	// satu galat pun.
	ambang := p.Ambang
	if ambang < 1 {
		ambang = 1
	}
	if p.berturut >= ambang {
		return AksiTindak, p.berturut, ""
	}
	return AksiBelumCukup, p.berturut, ""
}

func rounded(d time.Duration) time.Duration { return d.Round(time.Millisecond) }
