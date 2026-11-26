//! `memory_max` guard: physical footprint sampling and the consecutive-readings judge.

use std::time::Duration;

/// Consecutive readings above `memory_max` before a unit is stopped; one reading may be a short spike.
pub const MEMORY_STRIKES: u32 = 2;

/// Default spacing between footprint readings.
pub const DEFAULT_MEMORY_INTERVAL: Duration = Duration::from_secs(15);

/// Whether `footprint` can read anything on this platform; elsewhere `memory_max` is logged as not enforced.
pub const MEMORY_APPLIES: bool = cfg!(any(target_os = "macos", target_os = "linux", windows));

/// Counts consecutive readings above a ceiling.
#[derive(Debug, Default, Clone)]
pub struct MemoryJudge {
    over: u32,
}

impl MemoryJudge {
    /// Takes one reading; returns the current streak above `max` and whether it reached `MEMORY_STRIKES`.
    /// A `max` of 0 means no ceiling and also clears the streak, so a re-added ceiling starts from zero.
    pub fn record(&mut self, footprint: u64, max: u64) -> (u32, bool) {
        if max == 0 || footprint <= max {
            self.over = 0;
            return (0, false);
        }
        self.over += 1;
        (self.over, self.over >= MEMORY_STRIKES)
    }
}

/// Physical footprint of one process in bytes, including compressed and swapped memory (RSS misses a leak being paged out).
/// Reads the leader process only, not its group.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
pub fn footprint(pid: u32) -> std::io::Result<u64> {
    let pid = libc::c_int::try_from(pid).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: proc_pid_rusage writes at most one rusage_info_v2 into the buffer for RUSAGE_INFO_V2.
    let rc = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, info.as_mut_ptr().cast()) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: zero-initialised plain-old-data, filled by the successful call above.
    Ok(unsafe { info.assume_init() }.ri_phys_footprint)
}

/// Resident plus swapped memory of one process in bytes; the Linux counterpart of the macOS physical footprint.
#[cfg(target_os = "linux")]
pub fn footprint(pid: u32) -> std::io::Result<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status"))?;
    let kib = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.trim().strip_suffix("kB"))
            .and_then(|v| v.trim().parse::<u64>().ok())
    };
    let rss = kib("VmRSS:").ok_or_else(|| std::io::Error::other("VmRSS missing from /proc status"))?;
    Ok((rss + kib("VmSwap:").unwrap_or(0)) * 1024)
}

/// Private commit charge of one process in bytes (Task Manager's "Commit size"); paged-out memory still counts, as on macOS.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn footprint(pid: u32) -> std::io::Result<u64> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    // SAFETY: plain FFI call; a null handle is checked before use.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    // SAFETY: `handle` is open, `counters` is a writable PROCESS_MEMORY_COUNTERS_EX whose size is passed in `cb`.
    let ok = unsafe { GetProcessMemoryInfo(handle, (&raw mut counters).cast(), counters.cb) };
    let read_error = (ok == 0).then(std::io::Error::last_os_error);
    // SAFETY: `handle` came from OpenProcess and is closed exactly once.
    unsafe { CloseHandle(handle) };
    match read_error {
        Some(error) => Err(error),
        None => Ok(counters.PrivateUsage as u64),
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn footprint(_pid: u32) -> std::io::Result<u64> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "memory footprint is not read on this platform",
    ))
}

/// Human-readable byte size for log lines and stop reasons.
pub fn size_text(bytes: u64) -> String {
    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;
    if bytes >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.0} MB", bytes as f64 / MIB as f64)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1 << 20;

    #[test]
    fn judge_needs_consecutive_readings_over_the_ceiling() {
        let mut j = MemoryJudge::default();
        assert_eq!(j.record(50 * MB, 100 * MB), (0, false));
        assert_eq!(j.record(150 * MB, 100 * MB), (1, false), "first reading over only counts");
        assert_eq!(j.record(80 * MB, 100 * MB), (0, false), "a spike that comes back down resets");
        j.record(150 * MB, 100 * MB);
        assert_eq!(j.record(150 * MB, 100 * MB), (MEMORY_STRIKES, true));
    }

    #[test]
    fn judge_without_ceiling_never_acts_and_clears_the_streak() {
        let mut k = MemoryJudge::default();
        k.record(150 * MB, 100 * MB);
        assert_eq!(k.record(10 << 30, 0), (0, false));
        assert_eq!(k.record(150 * MB, 100 * MB), (1, false), "streak restarts after the ceiling was lifted");
    }

    #[test]
    fn judge_at_the_ceiling_is_not_over_it() {
        let mut e = MemoryJudge::default();
        e.record(100 * MB, 100 * MB);
        assert_eq!(e.record(100 * MB, 100 * MB), (0, false));
    }

    #[test]
    fn size_text_picks_a_unit() {
        assert_eq!(size_text(512), "512 B");
        assert_eq!(size_text(300 * MB), "300 MB");
        assert_eq!(size_text(3 << 29), "1.5 GB");
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn footprint_reads_this_process() {
        let bytes = footprint(std::process::id()).unwrap_or(0);
        assert!(bytes > MB, "own footprint should be at least 1 MB, got {bytes}");
    }
}
