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

fn env_lookup<'a>(env: &'a [(String, String)], key: &str, case_insensitive: bool) -> Option<&'a str> {
    if let Some((_, v)) = env.iter().find(|(k, _)| k == key) {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    if case_insensitive {
        for (k, v) in env {
            if k.eq_ignore_ascii_case(key) {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }
    None
}

fn windows_profile_from_bin(bin: &str) -> Option<String> {
    let bytes = bin.as_bytes();
    if bytes.len() < 10 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None;
    }
    let sep = bytes[2];
    if sep != b'\\' && sep != b'/' {
        return None;
    }
    let rest = &bin[3..];
    let mut parts = rest.split(['\\', '/']);
    let users = parts.next()?;
    let user = parts.next()?;
    if !users.eq_ignore_ascii_case("Users") || user.is_empty() {
        return None;
    }
    Some(format!("{}:\\Users\\{user}", &bin[..1]))
}

fn posix_home_from_bin(bin: &str) -> Option<String> {
    let trimmed = bin.strip_prefix('/')?;
    let mut parts = trimmed.split('/');
    let root = parts.next()?;
    let user = parts.next()?;
    if (root == "Users" || root == "home") && !user.is_empty() {
        return Some(format!("/{root}/{user}"));
    }
    None
}

/// Computes missing identity variables (`USERPROFILE`/`USERNAME` on Windows, `HOME`/`USER` on POSIX)
/// from the environment or the binary path so supervised CLI probes can locate their credentials.
pub fn missing_identity_env(bin: &Path, existing: &[(String, String)], is_windows: bool) -> Vec<(String, String)> {
    let (user_var, home_var) = if is_windows {
        ("USERNAME", "USERPROFILE")
    } else {
        ("USER", "HOME")
    };
    let bin_str = bin.to_string_lossy();
    let mut extra = Vec::new();
    let mut resolved_home = env_lookup(existing, home_var, is_windows).map(str::to_string);

    if resolved_home.is_none() {
        let candidate = if is_windows {
            match (
                env_lookup(existing, "HOMEDRIVE", true),
                env_lookup(existing, "HOMEPATH", true),
            ) {
                (Some(d), Some(p)) => Some(format!("{d}{p}")),
                _ => windows_profile_from_bin(&bin_str),
            }
        } else {
            posix_home_from_bin(&bin_str)
                .or_else(|| directories::UserDirs::new().map(|u| u.home_dir().to_string_lossy().into_owned()))
        };
        if let Some(home) = candidate.filter(|h| !h.is_empty()) {
            extra.push((home_var.to_string(), home.clone()));
            resolved_home = Some(home);
        }
    }

    if env_lookup(existing, user_var, is_windows).is_none() {
        let derived = if !is_windows {
            env_lookup(existing, "LOGNAME", false).map(str::to_string)
        } else {
            None
        }
        .or_else(|| {
            resolved_home
                .as_deref()
                .and_then(|h| h.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });
        if let Some(user) = derived.filter(|u| !u.is_empty()) {
            extra.push((user_var.to_string(), user));
        }
    }

    extra
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_identity_env_is_filled_only_when_missing() {
        let bin = Path::new(r"C:\Users\T490\.local\bin\claude.exe");
        assert_eq!(
            missing_identity_env(bin, &[], true),
            vec![
                ("USERPROFILE".into(), r"C:\Users\T490".into()),
                ("USERNAME".into(), "T490".into()),
            ]
        );
        assert_eq!(
            missing_identity_env(
                bin,
                &[("HOMEDRIVE".into(), "D:".into()), ("HOMEPATH".into(), r"\Profiles\ana".into())],
                true
            ),
            vec![
                ("USERPROFILE".into(), r"D:\Profiles\ana".into()),
                ("USERNAME".into(), "ana".into()),
            ]
        );
        assert_eq!(
            missing_identity_env(bin, &[("UserProfile".into(), r"C:\Users\zen".into())], true),
            vec![("USERNAME".into(), "zen".into())]
        );
        assert!(
            missing_identity_env(
                bin,
                &[("USERPROFILE".into(), r"C:\Users\zen".into()), ("USERNAME".into(), "someone".into())],
                true
            )
            .is_empty()
        );
        assert!(missing_identity_env(Path::new(r"C:\Tools\claude.exe"), &[], true).is_empty());
    }

    #[test]
    fn posix_identity_env_is_filled_only_when_missing() {
        let opt = Path::new("/opt/bin/claude");
        assert!(
            missing_identity_env(
                opt,
                &[("HOME".into(), "/Users/zen".into()), ("USER".into(), "zen".into())],
                false
            )
            .is_empty()
        );
        assert_eq!(
            missing_identity_env(opt, &[("HOME".into(), "/Users/zen".into())], false),
            vec![("USER".into(), "zen".into())]
        );
        let filled = missing_identity_env(Path::new("/Users/zen/.local/bin/claude"), &[], false);
        assert_eq!(
            filled,
            vec![("HOME".into(), "/Users/zen".into()), ("USER".into(), "zen".into())]
        );
    }
}
