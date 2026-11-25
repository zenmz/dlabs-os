//! Process limits management, including file descriptors (RLIMIT_NOFILE).

use crate::error::SupervisorError;

/// Desired file descriptor soft limit (10240 matches kern.maxfilesperproc on macOS).
pub const DESIRED_NOFILE: u64 = 10240;

/// Raises the current process RLIMIT_NOFILE soft limit so child processes inherit it.
#[cfg(unix)]
#[allow(unsafe_code)]
// Sets RLIMIT_NOFILE to 10240 so high-concurrency child processes do not exhaust descriptors on macOS/Linux.
pub fn raise_file_limit() -> Result<(u64, u64), SupervisorError> {
    unsafe {
        let mut rlim = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlim) != 0 {
            return Err(SupervisorError::Io(std::io::Error::last_os_error()));
        }
        let old_cur = rlim.rlim_cur;
        let mut target = DESIRED_NOFILE;
        if rlim.rlim_max < target {
            target = rlim.rlim_max;
        }
        if rlim.rlim_cur < target {
            rlim.rlim_cur = target;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &rlim) != 0 {
                return Err(SupervisorError::Io(std::io::Error::last_os_error()));
            }
        }
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut rlim) != 0 {
            return Err(SupervisorError::Io(std::io::Error::last_os_error()));
        }
        Ok((old_cur, rlim.rlim_cur))
    }
}

/// No-op on non-Unix platforms.
#[cfg(not(unix))]
pub fn raise_file_limit() -> Result<(u64, u64), SupervisorError> {
    Ok((0, 0))
}
