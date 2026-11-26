use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use crate::capabilities::bindings::dlabsos::plugin::process::ProcessOutput;

/// Cross-platform binary finder matching `App\Support\BinaryFinder`.
#[derive(Debug)]
pub struct BinaryFinder;

impl BinaryFinder {
    /// Locate executable on PATH and standard system installation directories.
    pub fn on_path(name: &str) -> Option<PathBuf> {
        if std::env::var("DLABS_FORCE_MISSING_BINARY").ok().as_deref() == Some(name) {
            return None;
        }

        // Disallow path separators in binary name to prevent directory traversal
        if name.contains('/') || name.contains('\\') {
            return None;
        }

        for dir in Self::path_directories() {
            for candidate in Self::candidate_names(name) {
                let full = dir.join(&candidate);
                if Self::is_executable(&full) {
                    return Some(full);
                }
            }
        }

        None
    }

    /// Search directories from PATH environment variable plus platform defaults.
    fn path_directories() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                if dir.is_dir() {
                    dirs.push(dir);
                }
            }
        }

        // Add standard install directories if missing
        #[cfg(target_os = "macos")]
        {
            let extras = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];
            for extra in extras {
                let p = PathBuf::from(extra);
                if p.is_dir() && !dirs.contains(&p) {
                    dirs.push(p);
                }
            }
            if let Some(home) = std::env::var_os("HOME") {
                let orb = PathBuf::from(home).join(".orbstack/bin");
                if orb.is_dir() && !dirs.contains(&orb) {
                    dirs.push(orb);
                }
            }
        }

        #[cfg(target_os = "linux")]
        {
            let extras = ["/usr/local/bin", "/usr/bin", "/bin", "/snap/bin"];
            for extra in extras {
                let p = PathBuf::from(extra);
                if p.is_dir() && !dirs.contains(&p) {
                    dirs.push(p);
                }
            }
        }

        dirs
    }

    /// Binary name candidates depending on platform.
    fn candidate_names(name: &str) -> Vec<String> {
        if cfg!(target_os = "windows") {
            vec![
                format!("{name}.exe"),
                format!("{name}.cmd"),
                format!("{name}.bat"),
                name.to_string(),
            ]
        } else {
            vec![name.to_string()]
        }
    }

    /// Check if path points to an executable file.
    fn is_executable(path: &Path) -> bool {
        if !path.is_file() {
            return false;
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(metadata) = path.metadata() {
                metadata.permissions().mode() & 0o111 != 0
            } else {
                false
            }
        }

        #[cfg(not(unix))]
        {
            true
        }
    }
}

/// Resolve an existing working directory beneath a granted filesystem scope.
pub fn resolve_cwd(root: &Path, cwd: &str) -> Result<PathBuf, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let candidate = Path::new(cwd);
    let candidate = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };
    let candidate = candidate.canonicalize().map_err(|e| e.to_string())?;
    if !candidate.is_dir() || !candidate.starts_with(&root) {
        return Err(format!("permission-denied: process:cwd:{cwd}"));
    }
    Ok(candidate)
}

/// Resolve a cwd relative to a granted filesystem scope, accepting its name as an alias.
pub fn resolve_scope_cwd(root: &Path, scope_name: &str, cwd: &str) -> Result<PathBuf, String> {
    if cwd == scope_name {
        resolve_cwd(root, ".")
    } else {
        resolve_cwd(root, cwd)
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_cwd, resolve_scope_cwd};

    #[test]
    fn resolve_scope_cwd_accepts_scope_name_as_alias() {
        let temp = tempfile::tempdir().unwrap();
        let scope = temp.path().join("projects");
        std::fs::create_dir(&scope).unwrap();

        assert_eq!(
            resolve_scope_cwd(&scope, "projects", "projects").unwrap(),
            scope.canonicalize().unwrap()
        );
    }

    #[test]
    fn resolve_scope_cwd_keeps_nested_paths_and_denies_outside_paths() {
        let temp = tempfile::tempdir().unwrap();
        let scope = temp.path().join("projects");
        let child = scope.join("child");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::create_dir(&outside).unwrap();

        assert_eq!(
            resolve_scope_cwd(&scope, "projects", "child").unwrap(),
            child.canonicalize().unwrap()
        );
        assert!(resolve_scope_cwd(&scope, "projects", outside.to_str().unwrap()).is_err());
    }

    #[test]
    fn resolve_cwd_allows_directory_within_scope() {
        let temp = tempfile::tempdir().unwrap();
        let child = temp.path().join("child");
        std::fs::create_dir(&child).unwrap();

        assert_eq!(resolve_cwd(temp.path(), "child").unwrap(), child.canonicalize().unwrap());
    }

    #[test]
    fn resolve_cwd_denies_directory_outside_scope() {
        let temp = tempfile::tempdir().unwrap();
        let scope = temp.path().join("scope");
        let outside = temp.path().join("outside");
        std::fs::create_dir(&scope).unwrap();
        std::fs::create_dir(&outside).unwrap();

        assert!(resolve_cwd(&scope, outside.to_str().unwrap()).is_err());
        assert!(resolve_cwd(&scope, "missing").is_err());
    }
}

/// Execute allowlisted binary with arguments, optional working directory, and timeout.
pub async fn process_run(
    program: &str,
    args: &[String],
    cwd: Option<&Path>,
    timeout: Duration,
) -> Result<ProcessOutput, String> {
    if program == "elevated" {
        return crate::elevated::run_elevated_verb(args).await;
    }

    let bin_path = BinaryFinder::on_path(program)
        .ok_or_else(|| format!("Program '{program}' not found on PATH or standard directories"))?;

    let mut cmd = Command::new(bin_path);
    cmd.args(args);
    if let Some(home) = std::env::var_os("HOME") {
        cmd.env("HOME", home);
    }
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd.stdin(Stdio::null());

    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn process '{program}': {e}"))?;

    let output = match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(res) => res.map_err(|e| format!("Process '{program}' execution error: {e}"))?,
        Err(_) => return Err(format!("Process '{program}' exceeded execution timeout")),
    };

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    Ok(ProcessOutput {
        exit_code,
        stdout,
        stderr,
    })
}
