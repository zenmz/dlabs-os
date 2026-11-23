//! Child process lifecycle, process groups, and graceful termination.

use crate::error::SupervisorError;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::{Child, Command};

/// Specification for spawning a supervised child process.
#[derive(Debug, Clone)]
pub struct ProcessSpec {
    pub name: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub cwd: PathBuf,
    pub stdout_path: Option<PathBuf>,
    pub stderr_path: Option<PathBuf>,
}

/// Supervised child process handle.
#[derive(Debug)]
pub struct ChildProcess {
    pub name: String,
    pub child: Child,
    pub pid: Option<u32>,
}

impl ChildProcess {
    /// Spawns a child process according to spec with process group isolation.
    pub fn spawn(spec: &ProcessSpec) -> Result<Self, SupervisorError> {
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args);
        cmd.current_dir(&spec.cwd);
        cmd.envs(&spec.env);

        if let Some(ref out_path) = spec.stdout_path {
            let out_file = crate::log::open_append(out_path)?;
            cmd.stdout(Stdio::from(out_file));
        } else {
            cmd.stdout(Stdio::null());
        }

        if let Some(ref err_path) = spec.stderr_path {
            let err_file = crate::log::open_append(err_path)?;
            cmd.stderr(Stdio::from(err_file));
        } else {
            cmd.stderr(Stdio::null());
        }

        cmd.stdin(Stdio::null());

        #[cfg(unix)]
        {
            // Puts child into its own process group via posix_spawnattr_setpgroup (NO fork/pre_exec).
            cmd.process_group(0);
        }

        let child = cmd.spawn()?;
        let pid = child.id();

        Ok(Self {
            name: spec.name.clone(),
            child,
            pid,
        })
    }

    /// Checks whether the child process is still alive.
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Gracefully stops the process: sends SIGTERM, waits for timeout, then SIGKILL.
    /// Returns true if forceful termination (SIGKILL) was required.
    pub async fn stop(&mut self, timeout: Duration) -> Result<bool, SupervisorError> {
        if !self.is_alive() {
            return Ok(false);
        }

        #[cfg(unix)]
        {
            if let Some(pid) = self.pid {
                let _ = kill_process_group(pid, libc::SIGTERM);
            }
        }

        #[cfg(not(unix))]
        {
            let _ = self.child.start_kill();
        }

        let wait_fut = self.child.wait();
        match tokio::time::timeout(timeout, wait_fut).await {
            Ok(res) => {
                let _ = res?;
                Ok(false)
            }
            Err(_) => {
                #[cfg(unix)]
                {
                    if let Some(pid) = self.pid {
                        let _ = kill_process_group(pid, libc::SIGKILL);
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = self.child.kill().await;
                }
                let _ = self.child.wait().await?;
                Ok(true)
            }
        }
    }
}

impl Drop for ChildProcess {
    fn drop(&mut self) {
        if self.is_alive() {
            #[cfg(unix)]
            {
                if let Some(pid) = self.pid {
                    let _ = kill_process_group(pid, libc::SIGKILL);
                }
            }
            #[cfg(not(unix))]
            {
                let _ = self.child.start_kill();
            }
        }
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
// Sends signal to process group so wrapped processes and sub-children die together.
fn kill_process_group(pid: u32, signal: i32) -> Result<(), std::io::Error> {
    let res = unsafe { libc::kill(-(pid as libc::pid_t), signal) };
    if res != 0 {
        let res_pid = unsafe { libc::kill(pid as libc::pid_t, signal) };
        if res_pid != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
