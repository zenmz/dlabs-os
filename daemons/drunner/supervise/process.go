package supervise

import (
	"crypto/sha256"
	"encoding/hex"
	"strings"
	"time"
)

// StartTime menerjemahkan keluaran `ps -o lstart=` jadi clock.
//
// Dipakai saat mengadopsi: tanpa ia, uptime unit yang diadopsi dihitung sejak
// DIADOPSI, bukan sejak prosesnya menyala — dan angka itu berbohong tepat pada
// keadaan yang paling perlu dibaca orang ("sudah berapa lama daemon ini hidup
// tanpa gangguan?"). Kalau formatnya tak terbaca, pemanggil memakai clock
// sekarang: uptime yang terlalu kecil lebih jujur daripada clock karangan.
func StartTime(lstart string) (time.Time, bool) {
	for _, format := range []string{"Mon Jan _2 15:04:05 2006", "Mon Jan 2 15:04:05 2006"} {
		if t, err := time.ParseInLocation(format, strings.TrimSpace(lstart), time.Local); err == nil {
			return t, true
		}
	}
	return time.Time{}, false
}

func ArgvFingerprint(perintah string) string {
	h := sha256.Sum256([]byte(perintah))
	return hex.EncodeToString(h[:])[:16]
}

// IsOurs menjawab apakah PID yang tercatat benar-benar proses yang dulu kita
// jalankan.
//
// Tiga hal diperiksa, dan ketiganya perlu: PID saja tak cukup karena nomor PID
// didaur ulang sistem, dan proses lain yang kebetulan mewarisi nomor itu akan
// kita adopsi lalu kita bunuh. Waktu start memisahkan daur ulang; baris
// perintah memisahkan proses yang kebetulan lahir pada detik yang sama.
func IsOurs(pid int, mulaiTercatat, argvTercatat string) bool {
	if !Alive(pid) {
		return false
	}
	mulai, perintah, err := ProcessInfo(pid)
	if err != nil {
		return false
	}
	return mulai == mulaiTercatat && ArgvFingerprint(perintah) == argvTercatat
}
