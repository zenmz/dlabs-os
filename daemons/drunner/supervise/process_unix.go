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

// ProcessInfo reads a PID's start time and command line through ps.
//
// Two separate calls rather than one with two columns: lstart output contains spaces and so
// does command, so a single combined line cannot be split without guessing column widths.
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
		return "", "", errors.New("process does not exist")
	}
	return mulai, perintah, nil
}

// Alive checks whether a PID still exists WITHOUT sending a real signal.
func Alive(pid int) bool {
	if pid <= 0 {
		return false
	}
	return syscall.Kill(pid, 0) == nil
}

// Spawn starts the process in its OWN process group.
//
// Setpgid is required, not excess caution: the ai-chat manifest runs /bin/sh -c "rm -f …;
// exec …" and DWebEnv's per-project processes are wrapped in /bin/zsh -lc. Killing the
// wrapper's PID leaves its child alive, still holding a port or socket, and the next spawn
// fails to bind — a failure that reads as "the daemon is broken" rather than as "the old one
// has not died yet".
func Spawn(argv []string, cwd string, env map[string]string, out, errF *os.File) (*exec.Cmd, error) {
	if len(argv) == 0 {
		return nil, errors.New("empty argv")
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

// StopProcess sends a signal to the WHOLE process group, waits out the deadline, then
// escalates to SIGKILL. Returns true when it had to reach SIGKILL.
func StopProcess(pid int, sinyalHalus syscall.Signal, tenggat time.Duration) (dipaksa bool) {
	pgid, err := syscall.Getpgid(pid)
	if err != nil || pgid <= 1 {
		// Without a valid process group the only safe target is the PID itself. Firing at
		// -1 would kill every process the user owns.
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
			// The child is dead; the remaining group members are swept once more so
			// grandchildren that did not die leave no port held.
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
