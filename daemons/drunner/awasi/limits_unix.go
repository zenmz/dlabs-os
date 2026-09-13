//go:build unix

package awasi

import (
	"fmt"
	"syscall"
)

// BatasBerkasDiinginkan adalah jumlah deskriptor berkas yang diminta runner
// untuk dirinya sendiri, dan karena itu untuk seluruh anaknya.
//
// Angkanya bukan tebakan longgar: `kern.maxfilesperproc` di macOS 10240, jadi
// meminta lebih hanya menghasilkan penolakan. Yang penting bukan nilai persisnya
// melainkan bahwa ia jauh di atas 256.
const BatasBerkasDiinginkan uint64 = 10240

// FileLimitApplies menandai apakah platform ini punya batas deskriptor per proses.
const FileLimitApplies = true

// NaikkanBatasBerkas menaikkan RLIMIT_NOFILE runner, dan mengembalikan batas
// lunak sebelum & sesudahnya.
//
// Ia lahir dari p2pd yang mati berulang saat direstart, dengan errno 24 —
// EMFILE, batas PER PROSES, bukan kuota mesin. Runner menyerah dengan vonis
// `crashloop`, satu kata yang menunjuk ke kode daemonnya dan bukan ke jatah
// deskriptor yang menampungnya.
//
// Yang terbukti: p2pd yang sama, dijalankan tangan, mati pada `ulimit -n 256`
// dengan galat itu dan hidup pada 10240 — di keadaan tenang ia memakai ~190
// deskriptor, jadi yang membunuhnya lonjakan saat menyala (contact-sync ke
// seluruh peer sekaligus), dan 190 pun sudah terlalu dekat ke 256.
//
// Yang TIDAK terbukti, dan karena itu tak boleh ditulis sebagai sebab: dari mana
// angka 256 itu datang. Sesudahnya runner selalu menyala dengan batas lunak
// 10240 — lewat `kickstart` maupun `bootout`+`bootstrap` — sehingga fungsi ini
// jadi no-op di mesin ini, dan keadaan yang membunuh p2pd tak bisa diulang.
// `launchctl limit maxfiles` melaporkan 256 tapi jelas bukan itu yang berlaku.
//
// Karena itu nilai fungsi ini terletak pada dua hal yang tetap berlaku entah
// sebabnya apa: ia mengangkat plafon di mesin yang memang memberi jatah sempit,
// dan ia MENCETAK plafon yang berlaku. Batas yang tak pernah disebut tak bisa
// dibedakan dari batas yang kebetulan cukup — dan itulah yang membuat kejadian
// pertama menghabiskan waktu pada tersangka yang salah.
func NaikkanBatasBerkas() (lama, baru uint64, err error) {
	var r syscall.Rlimit
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return 0, 0, fmt.Errorf("baca RLIMIT_NOFILE: %w", err)
	}
	lama = r.Cur

	target := BatasBerkasDiinginkan
	// Batas keras yang lebih rendah menang. Meminta di atasnya membuat
	// Setrlimit gagal seluruhnya, jadi batas lunak yang sebetulnya masih bisa
	// dinaikkan malah tak jadi naik sama sekali.
	if r.Max < target {
		target = r.Max
	}
	if lama >= target {
		return lama, lama, nil
	}

	r.Cur = target
	if err := syscall.Setrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("naikkan RLIMIT_NOFILE ke %d: %w", target, err)
	}

	// Dibaca ULANG, bukan diasumsikan dari nilai yang barusan ditulis: kernel
	// boleh memberi kurang dari yang diminta, dan angka yang dilaporkan harus
	// angka yang berlaku.
	if err := syscall.Getrlimit(syscall.RLIMIT_NOFILE, &r); err != nil {
		return lama, lama, fmt.Errorf("baca ulang RLIMIT_NOFILE: %w", err)
	}
	return lama, r.Cur, nil
}
