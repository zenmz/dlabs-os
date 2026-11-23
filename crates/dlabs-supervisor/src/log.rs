//! Rotating log file writer for stdout and stderr output.

use crate::error::SupervisorError;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

/// Configuration for file-based log rotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogConfig {
    /// Maximum size of log file before rotating.
    pub max_size_bytes: u64,
    /// Number of rotated log archives to keep.
    pub max_files: usize,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            max_size_bytes: 10 * 1024 * 1024,
            max_files: 3,
        }
    }
}

/// Rotates log files: file.log -> file.1.log -> file.2.log ...
pub fn rotate_if_needed(path: &Path, config: &LogConfig) -> Result<(), SupervisorError> {
    if !path.is_file() {
        return Ok(());
    }

    let meta = fs::metadata(path).map_err(SupervisorError::Io)?;
    if meta.len() < config.max_size_bytes {
        return Ok(());
    }

    for idx in (1..config.max_files).rev() {
        let src = rotated_path(path, idx);
        let dst = rotated_path(path, idx + 1);
        if src.is_file() {
            if idx + 1 > config.max_files {
                let _ = fs::remove_file(&src);
            } else {
                let _ = fs::rename(&src, &dst);
            }
        }
    }

    let first_rotated = rotated_path(path, 1);
    let _ = fs::rename(path, first_rotated);
    Ok(())
}

fn rotated_path(base: &Path, index: usize) -> PathBuf {
    let filename = base.file_name().unwrap_or_default().to_string_lossy();
    if let Some(ext) = base.extension().and_then(|e| e.to_str()) {
        let stem = &filename[..filename.len() - ext.len() - 1];
        base.with_file_name(format!("{stem}.{index}.{ext}"))
    } else {
        base.with_file_name(format!("{filename}.{index}"))
    }
}

/// Opens or creates a file in append mode.
pub fn open_append(path: &Path) -> Result<File, SupervisorError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(SupervisorError::Io)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(SupervisorError::Io)
}
