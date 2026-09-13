//go:build unix

package supervise

import (
	"errors"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"time"
)

// ProcessInfo membaca clock start dan baris perintah sebuah PID lewat ps.
//
// Dua panggilan terpisah, bukan satu dengan dua kolom: keluaran lstart memuat
// spasi dan command memuat spasi, jadi satu baris gabungan tak bisa dipecah
// tanpa menebak lebar kolom.
func ProcessInfo(pid int) (mulai, perintah string, err error) {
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

// Alive memeriksa apakah PID masih ada TANPA mengirim signalFor sungguhan.
func Alive(pid int) bool {
	if pid <= 0 {
		return false
	}
	return syscall.Kill(pid, 0) == nil
}

// Spawn men-spawn proses dalam process group SENDIRI.
//
// Setpgid wajib, bukan kehati-hatian berlebih: manifest ai-chat menjalankan
// /bin/sh -c "rm -f …; exec …" dan proses per-project DWebEnv dibungkus
// /bin/zsh -lc. Membunuh PID pembungkusnya meninggalkan anaknya hidup, masih
// memegang port atau socket, dan spawn berikutnya failed bind — kegagalan yang
// terbaca seperti "daemonnya rusak", bukan seperti "yang lama belum mati".
func Spawn(argv []string, cwd string, env map[string]string, out, errF *os.File) (*exec.Cmd, error) {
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

// StopProcess mengirim signalFor ke SELURUH process group, menunggu tenggat, lalu
// naik ke SIGKILL. Mengembalikan true kalau sampai harus di-SIGKILL.
func StopProcess(pid int, sinyalHalus syscall.Signal, tenggat time.Duration) (dipaksa bool) {
	pgid, err := syscall.Getpgid(pid)
	if err != nil || pgid <= 1 {
		// Tanpa process group yang sah, satu-satunya sasaran yang aman adalah
		// PID itu sendiri. Menembak -1 akan membunuh seluruh proses milik user.
		pgid = 0
	}

	send := func(sig syscall.Signal) {
		if pgid > 1 {
			_ = syscall.Kill(-pgid, sig)
			return
		}
		_ = syscall.Kill(pid, sig)
	}

	send(sinyalHalus)

	batas := time.Now().Add(tenggat)
	for time.Now().Before(batas) {
		if !Alive(pid) {
			// Anak sudah mati; sisa anggota grup disapu sekali lagi supaya
			// cucu yang tak ikut mati tak meninggalkan port terpakai.
			if pgid > 1 {
				_ = syscall.Kill(-pgid, syscall.SIGKILL)
			}
			return false
		}
		time.Sleep(50 * time.Millisecond)
	}

	send(syscall.SIGKILL)
	return true
}
