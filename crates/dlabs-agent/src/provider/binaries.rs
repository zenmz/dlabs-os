//! Agent CLI discovery: a supervised daemon's PATH is minimal, so the usual install dirs are searched first.

use std::path::{Path, PathBuf};

pub fn home_dir() -> PathBuf {
    directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap_or_else(std::env::temp_dir)
}

pub fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Install dirs of npm/bun/volta/asdf/nvm/fnm and Homebrew, per OS.
pub fn candidate_dirs(name: &str) -> Vec<PathBuf> {
    let home = home_dir();
    let mut dirs: Vec<PathBuf> = if cfg!(windows) {
        let appdata = env_nonempty("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Roaming"));
        let local = env_nonempty("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData/Local"));
        vec![
            home.join(".local/bin"),
            appdata.join("npm"),
            home.join(".volta/bin"),
            home.join(".bun/bin"),
            local.join("Programs"),
            local.join("Programs").join(name),
        ]
    } else {
        vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            home.join(".local/bin"),
            home.join(".volta/bin"),
            home.join(".bun/bin"),
            home.join(".asdf/shims"),
        ]
    };
    // newest node version first
    for (base, suffix) in [(home.join(".nvm/versions/node"), "bin"), (home.join(".local/share/fnm/node-versions"), "installation/bin")] {
        if let Ok(entries) = std::fs::read_dir(&base) {
            let mut found: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            found.sort();
            dirs.extend(found.into_iter().rev().map(|p| p.join(suffix)));
        }
    }
    dirs.push(home.join(".fnm/aliases/default/bin"));
    dirs
}

pub fn names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), format!("{name}.bat"), name.to_string()]
    } else {
        vec![name.to_string()]
    }
}

/// An explicit env override wins (and is the only answer when set); then the install dirs; then PATH.
pub fn resolve(name: &str, env_var: Option<&str>) -> Option<PathBuf> {
    if let Some(over) = env_var.and_then(env_nonempty) {
        let path = PathBuf::from(over);
        return path.is_file().then_some(path);
    }
    let mut dirs = candidate_dirs(name);
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    let names = names(name);
    dirs.iter()
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|candidate| is_runnable(candidate))
}

pub fn is_runnable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}
