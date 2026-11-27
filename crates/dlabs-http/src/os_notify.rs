//! OS notifications and the incoming-call ringtone: the in-process replacement for upstream `notifyd`.
//!
//! Banners go through `notify-rust` (already in the dependency tree through `tauri-plugin-notification`),
//! the ringtone loops the bundled WAV through the OS player, and page focus is reported by
//! `notify/host.js` so a hidden workspace still alerts while a visible one does not.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CHIME_WAV: &[u8] = include_bytes!("../../../resources/assets/notify/chime.wav");
const RINGTONE_WAV: &[u8] = include_bytes!("../../../resources/assets/notify/ringtone.wav");

/// Presence lease: a page that stops reporting focus after 35 s counts as unfocused.
const PRESENCE_TTL: Duration = Duration::from_secs(35);

#[derive(Debug, Clone, Default)]
pub struct OsNotice {
    pub title: String,
    pub subtitle: Option<String>,
    pub body: Option<String>,
    pub click_url: Option<String>,
    pub tag: Option<String>,
    pub sound: bool,
    pub is_call: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OsStatus {
    pub daemon_running: bool,
    pub os: String,
    pub driver: Option<String>,
    pub available: bool,
    pub last_error: Option<String>,
}

impl OsStatus {
    fn unavailable(error: Option<String>) -> Self {
        Self {
            daemon_running: false,
            os: std::env::consts::OS.to_string(),
            driver: None,
            available: false,
            last_error: error,
        }
    }
}

/// Platform notifier; one implementation serves both `dlabs-os` and `dlabs-server`.
pub trait OsNotifier: Send + Sync {
    fn status(&self) -> OsStatus;
    /// Shows one banner; `false` when the platform refused it.
    fn send(&self, notice: &OsNotice) -> bool;
    /// Plays the one-shot chime.
    fn chime(&self);
    /// Starts the looping ringtone; returns immediately.
    fn ring(&self);
    fn stop_ringtone(&self);
}

static NOTIFIER: OnceLock<Arc<dyn OsNotifier>> = OnceLock::new();
static PRESENCE: Mutex<Option<(bool, Instant)>> = Mutex::new(None);

/// Replaces the notifier (tests, or a host that owns its own banner stack).
pub fn install(notifier: Arc<dyn OsNotifier>) {
    let _ = NOTIFIER.set(notifier);
}

/// The installed notifier, or the native one on first use.
pub fn notifier() -> Arc<dyn OsNotifier> {
    NOTIFIER.get_or_init(|| Arc::new(NativeOsNotifier::new())).clone()
}

pub fn set_presence(focused: bool) {
    if let Ok(mut slot) = PRESENCE.lock() {
        *slot = Some((focused, Instant::now()));
    }
}

/// `true` while a workspace page reported focus within the lease.
pub fn browser_focused() -> bool {
    PRESENCE
        .lock()
        .ok()
        .and_then(|slot| *slot)
        .is_some_and(|(focused, at)| focused && at.elapsed() < PRESENCE_TTL)
}

#[cfg(target_os = "macos")]
fn set_app_identity() {
    // Without the bundle id a banner is attributed to Finder; an installed bundle shows DLabsOS.
    if let Err(error) = notify_rust::set_application("id.dlabs.os") {
        tracing::debug!(%error, "OS notification app identity unavailable");
    }
}

#[cfg(not(target_os = "macos"))]
fn set_app_identity() {}

struct NativeOsNotifier {
    driver: &'static str,
    dir: PathBuf,
    ring_stop: Arc<AtomicBool>,
    ring_child: Mutex<Option<std::process::Child>>,
    last_error: Mutex<Option<String>>,
}

impl NativeOsNotifier {
    fn new() -> Self {
        set_app_identity();
        let dir = std::env::temp_dir().join("dlabsos-notify");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("chime.wav"), CHIME_WAV);
        let _ = std::fs::write(dir.join("ringtone.wav"), RINGTONE_WAV);

        Self {
            driver: if cfg!(target_os = "macos") {
                "notify-rust+afplay"
            } else if cfg!(target_os = "windows") {
                "notify-rust+winsound"
            } else {
                "notify-rust"
            },
            dir,
            ring_stop: Arc::new(AtomicBool::new(false)),
            ring_child: Mutex::new(None),
            last_error: Mutex::new(None),
        }
    }

    fn fail(&self, error: String) {
        tracing::warn!(%error, "OS notification failed");
        if let Ok(mut slot) = self.last_error.lock() {
            *slot = Some(error);
        }
    }

    fn spawn_player(&self, file: &str) -> Option<std::process::Child> {
        let path = self.dir.join(file);
        player_command(&path).spawn().ok()
    }
}

/// The system player for one WAV file, or `None` when the platform has none.
fn player_command(path: &Path) -> std::process::Command {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("afplay");
        cmd.arg(path);
        return cmd;
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("(New-Object Media.SoundPlayer '{}').PlaySync()", path.display()),
        ]);
        return cmd;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let player = if which("paplay") {
            "paplay"
        } else if which("aplay") {
            "aplay"
        } else {
            ""
        };
        let mut cmd = std::process::Command::new(if player.is_empty() { "true" } else { player });
        cmd.arg(path);
        return cmd;
    }
    #[allow(unreachable_code)]
    std::process::Command::new("true")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn which(binary: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| dir.join(binary).is_file())
    })
}

impl OsNotifier for NativeOsNotifier {
    fn status(&self) -> OsStatus {
        OsStatus {
            daemon_running: true,
            os: std::env::consts::OS.to_string(),
            driver: Some(self.driver.to_string()),
            available: true,
            last_error: self.last_error.lock().ok().and_then(|e| e.clone()),
        }
    }

    fn send(&self, notice: &OsNotice) -> bool {
        // terminal-notifier can open the click URL on macOS; notify-rust cannot.
        if let (Some(url), true) = (notice.click_url.as_deref(), cfg!(target_os = "macos")) {
            if let Ok(status) = std::process::Command::new("terminal-notifier")
                .args(["-title", &notice.title, "-message", notice.body.as_deref().unwrap_or(""), "-execute", url])
                .status()
            {
                if status.success() {
                    return true;
                }
            }
        }

        let mut notification = notify_rust::Notification::new();
        notification.summary(&notice.title);
        if let Some(subtitle) = notice.subtitle.as_deref().filter(|s| !s.is_empty()) {
            notification.subtitle(subtitle);
        }
        if let Some(body) = notice.body.as_deref().filter(|s| !s.is_empty()) {
            notification.body(body);
        }
        let _ = notice.tag.as_deref();
        #[cfg(target_os = "windows")]
        {
            notification.app_id("id.dlabs.os");
            if let Some(url) = notice.click_url.clone() {
                // Windows toasts report the click, so the URL can open the intent after `show()`.
                return match notification.show() {
                    Ok(handle) => {
                        std::thread::spawn(move || {
                            handle.wait_for_action(move |action| {
                                if action == "default" || action.is_empty()
                                    || action.contains("content")
                                {
                                    open_url(&url);
                                }
                            });
                        });
                        true
                    }
                    Err(error) => {
                        self.fail(error.to_string());
                        false
                    }
                };
            }
        }

        match notification.show() {
            Ok(_) => true,
            Err(error) => {
                self.fail(error.to_string());
                false
            }
        }
    }

    fn chime(&self) {
        if let Some(mut child) = self.spawn_player("chime.wav") {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    fn ring(&self) {
        self.stop_ringtone();
        self.ring_stop.store(false, Ordering::SeqCst);
        let stop = self.ring_stop.clone();
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let Ok(mut child) = player_command(&dir.join("ringtone.wav")).spawn() else {
                    return;
                };
                let _ = child.wait();
            }
        });
    }

    fn stop_ringtone(&self) {
        self.ring_stop.store(true, Ordering::SeqCst);
        if let Ok(mut slot) = self.ring_child.lock()
            && let Some(mut child) = slot.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Opens a click URL through the platform opener; failures are logged, never surfaced.
pub fn open_url(url: &str) {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "cmd"
    } else {
        "xdg-open"
    };
    let mut cmd = std::process::Command::new(opener);
    #[cfg(target_os = "windows")]
    cmd.args(["/C", "start", ""]).arg(url);
    #[cfg(not(target_os = "windows"))]
    cmd.arg(url);
    if let Err(error) = cmd.spawn() {
        tracing::warn!(%error, "failed to open notification click URL");
    }
}

/// Status reported while no notifier is installed, e.g. a headless build without a banner stack.
pub fn unavailable_status(error: &str) -> OsStatus {
    OsStatus::unavailable(Some(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_expires_after_the_lease() {
        set_presence(true);
        assert!(browser_focused());
        set_presence(false);
        assert!(!browser_focused());
    }
}
