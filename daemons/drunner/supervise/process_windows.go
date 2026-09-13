//go:build windows

package supervise

import (
	"errors"
	"fmt"
	"os"
	"os/exec"
	"sync"
	"syscall"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

// Job object per child, standing in for the POSIX process group: closing it kills the
// whole tree, which is what Setpgid + Kill(-pgid) buys on Unix.
var (
	jobMu     sync.Mutex
	childJobs = map[int]windows.Handle{}
)

// ProcessInfo reads a PID's start time and program name through Win32.
//
// Unlike `ps -o command=` on POSIX this yields only the executable path, not the full argv,
// so two units running the same binary with different arguments look alike here. Start time
// is then the only thing separating them, and that is accepted knowingly: it still breaks
// PID reuse, which is what the check exists for.
func ProcessInfo(pid int) (mulai, perintah string, err error) {
	h, err := windows.OpenProcess(windows.PROCESS_QUERY_LIMITED_INFORMATION, false, uint32(pid))
	if err != nil {
		return "", "", fmt.Errorf("buka proses %d: %w", pid, err)
	}
	defer windows.CloseHandle(h)

	var dibuat, keluar, kernel, pengguna windows.Filetime
	if err := windows.GetProcessTimes(h, &dibuat, &keluar, &kernel, &pengguna); err != nil {
		return "", "", fmt.Errorf("baca clock proses %d: %w", pid, err)
	}

	buf := make([]uint16, windows.MAX_LONG_PATH)
	n := uint32(len(buf))
	if err := windows.QueryFullProcessImageName(h, 0, &buf[0], &n); err != nil {
		return "", "", fmt.Errorf("baca nama proses %d: %w", pid, err)
	}

	// Diformat persis seperti `ps -o lstart=` supaya StartTime() yang dipakai bersama
	// tak perlu tahu ia sedang membaca hasil Win32 atau hasil ps.
	mulai = time.Unix(0, dibuat.Nanoseconds()).Local().Format("Mon Jan _2 15:04:05 2006")
	return mulai, windows.UTF16ToString(buf[:n]), nil
}

// Alive memeriksa apakah PID masih ada TANPA mengirim signalFor sungguhan.
func Alive(pid int) bool {
	if pid <= 0 {
		return false
	}
	h, err := windows.OpenProcess(windows.PROCESS_QUERY_LIMITED_INFORMATION, false, uint32(pid))
	if err != nil {
		return false
	}
	defer windows.CloseHandle(h)

	var kode uint32
	if err := windows.GetExitCodeProcess(h, &kode); err != nil {
		return false
	}
	return kode == 259 // STILL_ACTIVE
}

// Spawn spawns the process in its OWN process group, then binds it to a job object.
//
// The Windows counterpart of Setpgid needs both halves: CREATE_NEW_PROCESS_GROUP makes
// CTRL_BREAK addressable to the child alone, and the job object is what takes the
// grandchildren down — without it a killed wrapper leaves its child holding the port.
func Spawn(argv []string, cwd string, env map[string]string, out, errF *os.File) (*exec.Cmd, error) {
	if len(argv) == 0 {
		return nil, errors.New("argv kosong")
	}
	cmd := exec.Command(argv[0], argv[1:]...)
	cmd.Dir = cwd
	cmd.Stdout = out
	cmd.Stderr = errF
	cmd.Stdin = nil

	cmd.Env = make([]string, 0, len(env)+4)
	for k, v := range env {
		cmd.Env = append(cmd.Env, k+"="+v)
	}
	// Unit env is built from scratch, which on Windows drops variables that are not mere
	// conveniences: without SystemRoot the child's own Go DNS resolver fails.
	for _, k := range []string{"SystemRoot", "windir", "TEMP", "TMP", "PATHEXT", "NUMBER_OF_PROCESSORS", "USERPROFILE"} {
		if _, ada := env[k]; !ada {
			if v := os.Getenv(k); v != "" {
				cmd.Env = append(cmd.Env, k+"="+v)
			}
		}
	}

	cmd.SysProcAttr = &syscall.SysProcAttr{CreationFlags: windows.CREATE_NEW_PROCESS_GROUP}

	if err := cmd.Start(); err != nil {
		return nil, err
	}

	sweepDeadJobs()
	if job, err := bindJob(cmd.Process.Pid); err == nil {
		jobMu.Lock()
		childJobs[cmd.Process.Pid] = job
		jobMu.Unlock()
	}
	return cmd, nil
}

// bindJob creates a job object that kills every member once its last handle closes.
func bindJob(pid int) (windows.Handle, error) {
	job, err := windows.CreateJobObject(nil, nil)
	if err != nil {
		return 0, err
	}

	info := windows.JOBOBJECT_EXTENDED_LIMIT_INFORMATION{
		BasicLimitInformation: windows.JOBOBJECT_BASIC_LIMIT_INFORMATION{
			LimitFlags: windows.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
		},
	}
	if _, err := windows.SetInformationJobObject(job, windows.JobObjectExtendedLimitInformation,
		uintptr(unsafe.Pointer(&info)), uint32(unsafe.Sizeof(info))); err != nil {
		windows.CloseHandle(job)
		return 0, err
	}

	h, err := windows.OpenProcess(windows.PROCESS_SET_QUOTA|windows.PROCESS_TERMINATE, false, uint32(pid))
	if err != nil {
		windows.CloseHandle(job)
		return 0, err
	}
	defer windows.CloseHandle(h)

	if err := windows.AssignProcessToJobObject(job, h); err != nil {
		windows.CloseHandle(job)
		return 0, err
	}
	return job, nil
}

// sweepDeadJobs closes job handles whose PID is gone, so the map does not grow without bound.
func sweepDeadJobs() {
	jobMu.Lock()
	defer jobMu.Unlock()
	for pid, job := range childJobs {
		if !Alive(pid) {
			windows.CloseHandle(job)
			delete(childJobs, pid)
		}
	}
}

// StopProcess sends CTRL_BREAK to the child's process group, waits out the deadline, then closes
// the job object so the whole tree dies. Returns true when it had to be forced.
//
// sinyalHalus is ignored: Windows offers no such choice, so TERM, INT, QUIT and HUP all
// collapse into the same CTRL_BREAK.
func StopProcess(pid int, sinyalHalus syscall.Signal, tenggat time.Duration) (dipaksa bool) {
	_ = sinyalHalus

	// Fails when the runner has no console (running as a service); not a reason to stop, since
	// the job-object escalation below still kills it.
	_ = windows.GenerateConsoleCtrlEvent(windows.CTRL_BREAK_EVENT, uint32(pid))

	batas := time.Now().Add(tenggat)
	for time.Now().Before(batas) {
		if !Alive(pid) {
			closeJob(pid)
			return false
		}
		time.Sleep(50 * time.Millisecond)
	}

	if !closeJob(pid) {
		// Tanpa job (mis. anak yang diadopsi, bukan yang kita spawn) sasarannya PID itu saja.
		if h, err := windows.OpenProcess(windows.PROCESS_TERMINATE, false, uint32(pid)); err == nil {
			windows.TerminateProcess(h, 1)
			windows.CloseHandle(h)
		}
	}
	return true
}

// closeJob closes the pid's job — KILL_ON_JOB_CLOSE takes the whole tree with it.
func closeJob(pid int) bool {
	jobMu.Lock()
	defer jobMu.Unlock()
	job, ada := childJobs[pid]
	if !ada {
		return false
	}
	windows.CloseHandle(job)
	delete(childJobs, pid)
	return true
}
