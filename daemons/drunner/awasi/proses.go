package awasi

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"time"
)

// InfoProses membaca waktu start dan baris perintah sebuah PID lewat ps.
//
// Dua panggilan terpisah, bukan satu dengan dua kolom: keluaran lstart memuat
// spasi dan command memuat spasi, jadi satu baris gabungan tak bisa dipecah
// tanpa menebak lebar kolom.
func InfoProses(pid int) (mulai, perintah string, err error) {
	baca := func(kolom string) (string, error) {
		out, err := exec.Command("ps", "-o", kolom+"=", "-p", fmt.Sprint(pid)).Output()
		if err != nil {
			return "", err
		}
		return strings.TrimSpace(string(out)), nil
	}
	if mulai, err = baca("lstart"); err != nil {
		return "", "", err
	}
	if perintah, err = baca("command"); err != nil {
		return "", "", err
	}
	if mulai == "" {
		return "", "", errors.New("proses tak ada")
	}
	return mulai, perintah, nil
}

// WaktuMulai menerjemahkan keluaran `ps -o lstart=` jadi waktu.
//
// Dipakai saat mengadopsi: tanpa ia, uptime unit yang diadopsi dihitung sejak
// DIADOPSI, bukan sejak prosesnya menyala — dan angka itu berbohong tepat pada
// keadaan yang paling perlu dibaca orang ("sudah berapa lama daemon ini hidup
// tanpa gangguan?"). Kalau formatnya tak terbaca, pemanggil memakai waktu
// sekarang: uptime yang terlalu kecil lebih jujur daripada waktu karangan.
func WaktuMulai(lstart string) (time.Time, bool) {
	for _, format := range []string{"Mon Jan _2 15:04:05 2006", "Mon Jan 2 15:04:05 2006"} {
		if t, err := time.ParseInLocation(format, strings.TrimSpace(lstart), time.Local); err == nil {
			return t, true
		}
	}
	return time.Time{}, false
}

func SidikArgv(perintah string) string {
	h := sha256.Sum256([]byte(perintah))
	return hex.EncodeToString(h[:])[:16]
}

// Hidup memeriksa apakah PID masih ada TANPA mengirim sinyal sungguhan.
func Hidup(pid int) bool {
	if pid <= 0 {
		return false
	}
	return syscall.Kill(pid, 0) == nil
}

// MilikKita menjawab apakah PID yang tercatat benar-benar proses yang dulu kita
// jalankan.
//
// Tiga hal diperiksa, dan ketiganya perlu: PID saja tak cukup karena nomor PID
// didaur ulang sistem, dan proses lain yang kebetulan mewarisi nomor itu akan
// kita adopsi lalu kita bunuh. Waktu start memisahkan daur ulang; baris
// perintah memisahkan proses yang kebetulan lahir pada detik yang sama.
func MilikKita(pid int, mulaiTercatat, argvTercatat string) bool {
	if !Hidup(pid) {
		return false
	}
	mulai, perintah, err := InfoProses(pid)
	if err != nil {
		return false
	}
	return mulai == mulaiTercatat && SidikArgv(perintah) == argvTercatat
}

// Jalankan men-spawn proses dalam process group SENDIRI.
//
// Setpgid wajib, bukan kehati-hatian berlebih: manifest ai-chat menjalankan
// /bin/sh -c "rm -f …; exec …" dan proses per-project DWebEnv dibungkus
// /bin/zsh -lc. Membunuh PID pembungkusnya meninggalkan anaknya hidup, masih
// memegang port atau socket, dan spawn berikutnya gagal bind — kegagalan yang
// terbaca seperti "daemonnya rusak", bukan seperti "yang lama belum mati".
func Jalankan(argv []string, cwd string, env map[string]string, out, errF *os.File) (*exec.Cmd, error) {
	if len(argv) == 0 {
		return nil, errors.New("argv kosong")
	}
	cmd := exec.Command(argv[0], argv[1:]...)
	cmd.Dir = cwd
	cmd.Stdout = out
	cmd.Stderr = errF
	cmd.Stdin = nil

	cmd.Env = make([]string, 0, len(env))
	for k, v := range env {
		cmd.Env = append(cmd.Env, k+"="+v)
	}

	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}

	if err := cmd.Start(); err != nil {
		return nil, err
	}
	return cmd, nil
}

// Hentikan mengirim sinyal ke SELURUH process group, menunggu tenggat, lalu
// naik ke SIGKILL. Mengembalikan true kalau sampai harus di-SIGKILL.
func Hentikan(pid int, sinyalHalus syscall.Signal, tenggat time.Duration) (dipaksa bool) {
	pgid, err := syscall.Getpgid(pid)
	if err != nil || pgid <= 1 {
		// Tanpa process group yang sah, satu-satunya sasaran yang aman adalah
		// PID itu sendiri. Menembak -1 akan membunuh seluruh proses milik user.
		pgid = 0
	}

	kirim := func(sig syscall.Signal) {
		if pgid > 1 {
			_ = syscall.Kill(-pgid, sig)
			return
		}
		_ = syscall.Kill(pid, sig)
	}

	kirim(sinyalHalus)

	batas := time.Now().Add(tenggat)
	for time.Now().Before(batas) {
		if !Hidup(pid) {
			// Anak sudah mati; sisa anggota grup disapu sekali lagi supaya
			// cucu yang tak ikut mati tak meninggalkan port terpakai.
			if pgid > 1 {
				_ = syscall.Kill(-pgid, syscall.SIGKILL)
			}
			return false
		}
		time.Sleep(50 * time.Millisecond)
	}

	kirim(syscall.SIGKILL)
	return true
}
