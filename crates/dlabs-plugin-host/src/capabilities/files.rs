use std::path::{Component, Path, PathBuf};

/// Resolve a relative path within a scoped root directory, strictly rejecting path traversal.
pub fn resolve_scoped_path(root: &Path, rel_path: &str) -> Result<PathBuf, String> {
    let mut normalized = PathBuf::new();
    for comp in Path::new(rel_path).components() {
        match comp {
            Component::Normal(c) => normalized.push(c),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(
                    "path traversal rejected: parent directory components not permitted"
                        .to_string(),
                );
            }
            Component::RootDir | Component::Prefix(_) => {
                // Strip root/prefix to avoid absolute paths escaping root
            }
        }
    }

    let target = root.join(normalized);

    // If target exists, canonicalize and verify it starts with canonical root
    if target.exists() {
        let canon_target = target.canonicalize().map_err(|e| e.to_string())?;
        let canon_root = root.canonicalize().map_err(|e| e.to_string())?;
        if !canon_target.starts_with(&canon_root) {
            return Err("path traversal rejected: target escapes scope root".to_string());
        }
        Ok(canon_target)
    } else {
        // For non-existent target, verify parent if it exists
        if let Some(parent) = target.parent()
            && parent.exists()
        {
            let canon_parent = parent.canonicalize().map_err(|e| e.to_string())?;
            let canon_root = root.canonicalize().map_err(|e| e.to_string())?;
            if !canon_parent.starts_with(&canon_root) {
                return Err("path traversal rejected: parent escapes scope root".to_string());
            }
        }
        Ok(target)
    }
}

/// Read raw bytes from a file within an authorized scope root.
pub async fn files_read(root: &Path, path: &str) -> Result<Vec<u8>, String> {
    let target = resolve_scoped_path(root, path)?;
    tokio::fs::read(&target).await.map_err(|e| e.to_string())
}

/// Write raw bytes to a file within an authorized scope root.
pub async fn files_write(root: &Path, path: &str, content: &[u8]) -> Result<(), String> {
    let target = resolve_scoped_path(root, path)?;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| e.to_string())?;
    }
    tokio::fs::write(&target, content)
        .await
        .map_err(|e| e.to_string())
}

/// Delete a file or directory within an authorized scope root.
pub async fn files_delete(root: &Path, path: &str) -> Result<(), String> {
    let target = resolve_scoped_path(root, path)?;
    if !target.exists() {
        return Ok(());
    }
    if target.is_dir() {
        tokio::fs::remove_dir_all(&target)
            .await
            .map_err(|e| e.to_string())
    } else {
        tokio::fs::remove_file(&target)
            .await
            .map_err(|e| e.to_string())
    }
}

/// List file and directory entries within an authorized scope root.
pub async fn files_list(root: &Path, path: &str) -> Result<Vec<String>, String> {
    let target = resolve_scoped_path(root, path)?;
    if !target.exists() {
        return Ok(Vec::new());
    }

    let mut entries = tokio::fs::read_dir(&target)
        .await
        .map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}
