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

    let canonical_root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut resolved = canonical_root.clone();

    let mut components = normalized.components().peekable();
    while let Some(Component::Normal(component)) = components.next() {
        resolved.push(component);

        match std::fs::symlink_metadata(&resolved) {
            Ok(_) => {
                resolved = resolved.canonicalize().map_err(|e| e.to_string())?;
                if !resolved.starts_with(&canonical_root) {
                    return Err("path traversal rejected: target escapes scope root".to_string());
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                for component in components {
                    resolved.push(component.as_os_str());
                }
                break;
            }
            Err(error) => return Err(error.to_string()),
        }
    }

    Ok(resolved)
}

#[cfg(all(test, unix))]
mod tests {
    use super::resolve_scoped_path;
    use std::os::unix::fs::symlink;

    #[test]
    fn rejects_existing_and_nonexistent_targets_beneath_escaping_symlink() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("existing.txt"), b"outside").unwrap();
        symlink(&outside, root.join("escape")).unwrap();

        assert!(resolve_scoped_path(&root, "escape/existing.txt").is_err());
        assert!(resolve_scoped_path(&root, "escape/new/nested.txt").is_err());
    }

    #[test]
    fn permits_nonexistent_suffix_beneath_in_scope_path() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        assert_eq!(
            resolve_scoped_path(root, "new/nested.txt").unwrap(),
            root.canonicalize().unwrap().join("new/nested.txt")
        );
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

/// Directory entries with their kind, so a browser does not have to guess "folder" from the name.
pub async fn files_list_typed(root: &Path, path: &str) -> Result<Vec<(String, String)>, String> {
    let target = resolve_scoped_path(root, path)?;
    if !target.exists() {
        return Ok(Vec::new());
    }
    let mut entries = tokio::fs::read_dir(&target).await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let kind = match entry.file_type().await {
            Ok(t) if t.is_dir() => "dir",
            Ok(t) if t.is_symlink() => {
                // A link to a directory inside the scope browses like one; anything else stays a file.
                if entry.path().is_dir() { "dir" } else { "file" }
            }
            _ => "file",
        };
        out.push((name, kind.to_string()));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Creates a directory (and missing parents) inside the scope.
pub async fn files_create_dir(root: &Path, path: &str) -> Result<(), String> {
    let target = resolve_scoped_path(root, path)?;
    tokio::fs::create_dir_all(&target).await.map_err(|e| e.to_string())
}

/// Renames or moves an entry; both sides stay inside the scope.
pub async fn files_rename(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let source = resolve_scoped_path(root, from)?;
    let target = resolve_scoped_path(root, to)?;
    if !source.exists() {
        return Err(format!("no such entry: {from}"));
    }
    if target.exists() {
        return Err(format!("already exists: {to}"));
    }
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| e.to_string())?;
    }
    tokio::fs::rename(&source, &target).await.map_err(|e| e.to_string())
}
