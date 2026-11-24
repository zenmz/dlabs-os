//! PTY Session holding the underlying terminal process, scrollback ring buffer, and subscribers.

use chrono::{DateTime, Utc};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc;
use tracing::{debug, info};

/// Active terminal session with a PTY process and scrollback replay.
pub struct Session {
    pub id: String,
    pub cwd: PathBuf,
    pub created: DateTime<Utc>,
    alive: Arc<AtomicBool>,
    last_active: Arc<Mutex<Instant>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    ring: Arc<Mutex<VecDeque<u8>>>,
    _ring_cap: usize,
    subs: Arc<Mutex<HashMap<usize, mpsc::Sender<Vec<u8>>>>>,
    next_sub_id: AtomicUsize,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    pub tmux_name: Option<String>,
    pub explicit_close: Arc<AtomicBool>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .field("cwd", &self.cwd)
            .field("created", &self.created)
            .field("alive", &self.alive.load(Ordering::SeqCst))
            .field("tmux_name", &self.tmux_name)
            .finish()
    }
}

impl Session {
    /// Creates and spawns a new terminal session.
    pub fn spawn(
        id: &str,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
        shell: &str,
        tmux_path: Option<&Path>,
        ring_cap: usize,
    ) -> anyhow::Result<Arc<Self>> {
        let pty_system = native_pty_system();
        let pair = pty_system.openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })?;

        let (cmd, tmux_name) = if let Some(tmux) = tmux_path {
            let name = format!("dcode_{}", sanitize_tmux(id));
            let mut b = CommandBuilder::new(tmux);
            b.args([
                "new-session",
                "-A",
                "-s",
                &name,
                "-c",
                cwd.to_str().unwrap_or("."),
                "-x",
                &cols.to_string(),
                "-y",
                &rows.to_string(),
                ";",
                "set-option",
                "status",
                "off",
            ]);
            (b, Some(name))
        } else {
            let mut b = CommandBuilder::new(shell);
            #[cfg(unix)]
            b.arg("-l"); // login shell on unix
            b.cwd(&cwd);
            (b, None)
        };

        let mut cmd = cmd;
        cmd.env("TERM", "xterm-256color");

        let child = pair.slave.spawn_command(cmd)?;
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;

        let alive = Arc::new(AtomicBool::new(true));
        let last_active = Arc::new(Mutex::new(Instant::now()));
        let ring = Arc::new(Mutex::new(VecDeque::with_capacity(ring_cap)));
        let subs = Arc::new(Mutex::new(HashMap::new()));
        let explicit_close = Arc::new(AtomicBool::new(false));

        let sess = Arc::new(Self {
            id: id.to_string(),
            cwd,
            created: Utc::now(),
            alive: Arc::clone(&alive),
            last_active: Arc::clone(&last_active),
            master: Arc::new(Mutex::new(pair.master)),
            writer: Arc::new(Mutex::new(writer)),
            ring: Arc::clone(&ring),
            _ring_cap: ring_cap,
            subs: Arc::clone(&subs),
            next_sub_id: AtomicUsize::new(1),
            child: Arc::new(Mutex::new(child)),
            tmux_name,
            explicit_close,
        });

        // Spawn background reader thread to pump PTY output into ring buffer & subscribers
        let sess_id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let mut buf = [0u8; 32 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        let chunk = buf[..n].to_vec();

                        // 1. Append to scrollback ring buffer
                        if let Ok(mut r) = ring.lock() {
                            r.extend(&chunk);
                            while r.len() > ring_cap {
                                r.pop_front();
                            }
                        }

                        // 2. Update last active timestamp
                        if let Ok(mut la) = last_active.lock() {
                            *la = Instant::now();
                        }

                        // 3. Broadcast to all active subscribers
                        if let Ok(mut map) = subs.lock() {
                            let mut dead = Vec::new();
                            for (&sub_id, tx) in map.iter() {
                                if tx.try_send(chunk.clone()).is_err() {
                                    // Subscriber channel full or closed -> disconnect slow subscriber
                                    dead.push(sub_id);
                                }
                            }
                            for dead_id in dead {
                                map.remove(&dead_id);
                            }
                        }
                    }
                    Err(e) => {
                        debug!(session = %sess_id, error = %e, "pty reader finished");
                        break;
                    }
                }
            }

            alive.store(false, Ordering::SeqCst);
            if let Ok(mut map) = subs.lock() {
                map.clear();
            }
            debug!(session = %sess_id, "session process exited");
        });

        Ok(sess)
    }

    /// Writes raw input bytes (keystrokes) to the PTY.
    pub fn write_input(&self, data: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(data);
            let _ = w.flush();
        }
    }

    /// Resizes the PTY window dimensions.
    pub fn resize(&self, cols: u16, rows: u16) {
        if cols == 0 || rows == 0 {
            return;
        }
        if let Ok(m) = self.master.lock() {
            let _ = m.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    /// Attaches a new subscriber, immediately delivering the scrollback snapshot.
    pub fn add_subscriber(&self) -> (usize, mpsc::Receiver<Vec<u8>>) {
        let id = self.next_sub_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel(256);

        // Snapshot scrollback ring buffer to send immediately
        let snapshot = if let Ok(r) = self.ring.lock() {
            r.iter().copied().collect::<Vec<u8>>()
        } else {
            Vec::new()
        };

        if !snapshot.is_empty() {
            let _ = tx.try_send(snapshot);
        }

        if let Ok(mut map) = self.subs.lock() {
            map.insert(id, tx);
        }

        (id, rx)
    }

    /// Removes a subscriber by ID.
    pub fn remove_subscriber(&self, id: usize) {
        if let Ok(mut map) = self.subs.lock() {
            map.remove(&id);
        }
    }

    /// Returns current active subscriber count.
    pub fn subscriber_count(&self) -> usize {
        if let Ok(map) = self.subs.lock() {
            map.len()
        } else {
            0
        }
    }

    /// Returns the last active instant.
    pub fn last_active(&self) -> Instant {
        if let Ok(la) = self.last_active.lock() {
            *la
        } else {
            Instant::now()
        }
    }

    /// Whether the process is still running.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Evicts the session from memory by terminating the current PTY process.
    /// Backing tmux session (if any) remains intact so client can reattach.
    pub fn evict(&self) {
        self.alive.store(false, Ordering::SeqCst);
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }

    /// Closes the session and terminates child processes.
    pub fn close(&self, tmux_path: Option<&Path>) {
        self.explicit_close.store(true, Ordering::SeqCst);
        self.alive.store(false, Ordering::SeqCst);

        // Kill child process
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }

        // If backed by tmux, explicitly kill the tmux session
        if let (Some(tmux), Some(name)) = (tmux_path, &self.tmux_name) {
            let _ = std::process::Command::new(tmux)
                .args(["kill-session", "-t", name])
                .output();
            info!(session = %self.id, tmux = %name, "killed backing tmux session");
        }
    }
}

/// Sanitizes a string for use as a tmux session name (alphanumeric and underscore only).
pub fn sanitize_tmux(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}
