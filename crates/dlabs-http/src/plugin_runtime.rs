use crate::router::AppState;
use crate::workspace::workflow_relay;
use dlabs_config::Config;
use dlabs_db::DbPool;
use dlabs_events::EventBus;
use dlabs_jobs::WorkerPool;
use dlabs_plugin_host::dispatch::{spawn_bus_dispatch, start_package_job_worker};
use dlabs_plugin_host::{CompileCache, HostEngine, PackagePermissions, PluginHostManager, PluginHostServices};
use dlabs_p2p::P2pHandle;
use dlabs_realtime::Broadcaster;
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

/// Creates plugin host services and loads installed plugin WebAssembly backends.
pub async fn initialize_plugin_host(
    config: &Config,
    pool: &DbPool,
    event_bus: Arc<EventBus>,
    p2p: Arc<P2pHandle>,
    broadcaster: Option<Arc<Broadcaster>>,
) -> Result<Arc<PluginHostManager>, Box<dyn std::error::Error + Send + Sync>> {
    let packages_dir = config.packages_data_dir();
    let cache_dir = config.data_dir.join("plugin-cache");
    tokio::fs::create_dir_all(&packages_dir).await?;
    tokio::fs::create_dir_all(&cache_dir).await?;

    let rows = sqlx::query("SELECT key, value FROM settings")
        .fetch_all(pool.inner())
        .await?;
    let settings = rows
        .into_iter()
        .filter_map(|row| {
            let key: String = row.try_get("key").ok()?;
            let value: Option<String> = row.try_get("value").ok()?;
            Some((key, value.unwrap_or_default()))
        })
        .collect::<HashMap<_, _>>();

    dlabs_jobs::init_jobs_table(pool).await?;

    let app_key = config
        .secrets
        .app_key
        .clone()
        .or_else(|| std::env::var("APP_KEY").ok());
    let previous_keys = config
        .secrets
        .app_previous_keys
        .clone()
        .or_else(|| std::env::var("APP_PREVIOUS_KEYS").ok());
    let encrypter = app_key.as_deref().and_then(|key| {
        match dlabs_crypt::Encrypter::from_env(key, previous_keys.as_deref()) {
            Ok(encrypter) => Some(Arc::new(encrypter)),
            Err(error) => {
                warn!(%error, "Could not initialize plugin host encryption");
                None
            }
        }
    });

    let roots = config.package_roots();
    let projects_dir = roots.installed.join("projects");
    tokio::fs::create_dir_all(&projects_dir).await?;
    let home_dir = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let mut settings = settings;
    // host-owned and never persisted: guests reach kernel services under any profile
    settings.insert(
        "kernel.ports".to_string(),
        serde_json::json!({
            "ai_chat": config.ports.ai_chat,
            "p2p": config.ports.p2p,
            "metrics": config.ports.metrics,
            "core": config.ports.core,
        })
        .to_string(),
    );
    if let Some(ref home) = home_dir {
        settings.insert("kernel.home_dir".to_string(), home.to_string_lossy().into_owned());
    }
    // The terminal service is started after the plugin host, so its token is created here first: the same file backs
    // both, and a guest reaches the socket only through the config its own route hands the browser.
    let pty_token_path = config.data_dir.join("daemons").join("dcode").join("token");
    if let Ok(token) = dlabs_pty::load_or_create_token(Some(&pty_token_path)) {
        settings.insert(
            "kernel.pty".to_string(),
            serde_json::json!({
                "host": "127.0.0.1",
                "port": config.ports.pty,
                "token": token,
            })
            .to_string(),
        );
    }

    let services = Arc::new(PluginHostServices {
        settings: Arc::new(RwLock::new(settings)),
        encrypter,
        i18n: Arc::new(dlabs_i18n::I18n::default()),
        base_packages_dir: packages_dir,
        projects_dir: Some(projects_dir),
        home_dir,
        workspace_dir: Some(config.workspace_root.clone()),
        http_client: reqwest::Client::new(),
        event_bus,
        broadcaster,
        job_queue: Some(Arc::new(dlabs_jobs::JobQueue::new(pool.clone()))),
        p2p: Some(p2p),
        license_resolver: Arc::new(RwLock::new(Some(crate::licensing_routes::package_license_resolver(pool.clone(), roots)))),
        core_provider: Arc::new(RwLock::new(None)),
        notify_sink: Arc::new(RwLock::new(None)),
        agent_base_url: Some(format!("http://127.0.0.1:{}", config.ports.ai_chat)),
        package_caller: Arc::new(RwLock::new(None)),
        package_admin: Arc::new(RwLock::new(None)),
        keyvault_storage: Some(config.storage_dir()),
    });
    let engine = Arc::new(HostEngine::new()?);
    let cache = Arc::new(CompileCache::new(cache_dir));
    let manager = Arc::new(PluginHostManager::with_services(engine, cache, services));
    manager.set_core_db(pool.inner().clone()).await?;
    manager.register_dispatcher().await;

    let package_dirs = roots
        .roots()
        .flat_map(|root| dlabs_config::PACKAGE_KINDS.map(|kind| root.join(kind)))
        .flat_map(|kind_dir| sorted_subdirectories(&kind_dir));
    for package_dir in package_dirs {
        if !package_enabled(&roots, &package_dir).await {
            continue;
        }
        match load_package_backend(&manager, &package_dir).await {
            Ok(Some(slug)) => info!(slug, "Loaded installed plugin backend"),
            Ok(None) => {}
            Err(error) => warn!(path = %package_dir.display(), %error, "Could not load installed plugin backend"),
        }
    }
    Ok(manager)
}

/// Reads the manifest of a package directory; `None` when absent or unparsable.
async fn package_enabled(roots: &dlabs_config::PackageRoots<'_>, package_dir: &Path) -> bool {
    let Ok(bytes) = tokio::fs::read(package_dir.join("manifest.json")).await else {
        return false;
    };
    let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) else {
        return false;
    };
    roots.is_enabled(package_dir, &manifest)
}

/// Loads the WASM backend declared by `package_dir/manifest.json`; `Ok(None)` when the package has no backend.
pub async fn load_package_backend(manager: &PluginHostManager, package_dir: &Path) -> Result<Option<String>, String> {
    let manifest_path = package_dir.join("manifest.json");
    let manifest_bytes = match tokio::fs::read(&manifest_path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("read manifest: {error}")),
    };
    let manifest: Value = serde_json::from_slice(&manifest_bytes).map_err(|error| format!("parse manifest: {error}"))?;
    let slug = manifest
        .get("slug")
        .and_then(Value::as_str)
        .ok_or_else(|| "manifest has no slug".to_string())?;
    let server = manifest.get("server");
    let entry = server.and_then(|server| server.get("entry")).and_then(Value::as_str);
    let wasm_path = if let Some(entry) = entry {
        safe_package_path(package_dir, entry).ok_or_else(|| format!("unsafe backend path {entry}"))?
    } else if let Some(backend) = manifest.get("backend").and_then(Value::as_str) {
        safe_package_path(package_dir, backend)
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("wasm"))
            .unwrap_or_else(|| package_dir.join("server/backend.wasm"))
    } else {
        return Ok(None);
    };
    if !wasm_path.is_file() || wasm_path.extension().and_then(|ext| ext.to_str()) != Some("wasm") {
        return Ok(None);
    }
    let wasm = tokio::fs::read(&wasm_path)
        .await
        .map_err(|error| format!("read {}: {error}", wasm_path.display()))?;
    let version = manifest.get("version").and_then(Value::as_str).unwrap_or("0.0.0");
    let permissions = PackagePermissions::from_manifest_value(&manifest)?;
    let migrations_dir = package_dir.join("server").join("migrations");
    manager
        .load_package_with_options(slug, version, &wasm, None, Some(permissions), Some(&migrations_dir))
        .await
        .map_err(|error| error.to_string())?;
    Ok(Some(slug.to_string()))
}

/// Background package runtime: P2P mailbox delivery, bus events to guests, and the package job worker.
#[derive(Debug, Default)]
pub struct PackageRuntime {
    worker: Option<WorkerPool>,
    schedule: Option<crate::package_jobs::PackageJobSchedule>,
    tasks: Vec<JoinHandle<()>>,
}

impl PackageRuntime {
    /// Stops the job worker and the dispatch loops.
    pub fn shutdown(self) {
        if let Some(worker) = &self.worker {
            worker.stop();
        }
        if let Some(schedule) = self.schedule {
            schedule.shutdown();
        }
        for task in self.tasks {
            task.abort();
        }
    }
}

/// Starts guest dispatch for the plugin manager in `state`; call once after packages are loaded.
pub async fn start_package_runtime(state: &AppState) -> PackageRuntime {
    let Some(manager) = state.plugin_manager.clone() else {
        return PackageRuntime::default();
    };
    manager.services().set_core_provider(Arc::new(crate::core_provider::HostCore::new(state.clone()))).await;
    manager.services().set_notify_sink(Arc::new(HostNotify { state: state.clone() })).await;
    crate::package_admin::attach(state).await;
    let mut tasks = Vec::new();
    if let Some(bus) = &state.event_bus {
        tasks.push(spawn_bus_dispatch(manager.clone(), bus));
    }
    if let Some(node) = state.p2p_node.clone() {
        let inbound = P2pInbound::new(state.clone(), manager.clone(), node);
        tasks.push(tokio::spawn(inbound.run()));
    }
    let worker = match manager.services().job_queue.clone() {
        Some(queue) => Some(start_package_job_worker(manager.clone(), (*queue).clone()).await),
        None => None,
    };
    // Manifest `jobs[]` replace the Laravel console schedules: registered after the guests load.
    let schedule = Some(crate::package_jobs::start(state, manager).await);
    // Upstream runs `p2p:blob-pins:sync` from `p2p:listen` once the packages are known.
    let boot_state = state.clone();
    tasks.push(tokio::spawn(async move { crate::p2p_pins::sync_at_boot(&boot_state).await }));
    PackageRuntime { worker, schedule, tasks }
}

const INBOX_DRAIN_EVERY: Duration = Duration::from_secs(60);
const LAGGED_DRAIN_MIN_GAP: Duration = Duration::from_secs(5);
const INBOX_DRAIN_LIMIT: usize = 500;
const MAX_ITEM_FAILURES: u32 = 5;
const PARK_AFTER_SECS: i64 = 60 * 60;
const DEAD_LETTER_PAYLOAD_MAX: usize = 65536;
const RECENTLY_ACKED_CAP: usize = 1024;

type MailboxKey = (String, String);

/// In-process `p2p:listen`: every mailbox and feed frame goes to the owning packages; mailboxes are acked,
/// failed frames retry during `drain()` until parked in `p2p_mailbox_dead_letters`, and declared feeds auto-subscribe + catch up.
pub struct P2pInbound {
    state: AppState,
    manager: Arc<PluginHostManager>,
    node: Arc<P2pHandle>,
    failures: HashMap<MailboxKey, (u32, i64)>,
    recently_acked: VecDeque<MailboxKey>,
    recently_acked_set: HashSet<MailboxKey>,
    pending_feeds: VecDeque<Value>,
    pending_feed_keys: HashSet<MailboxKey>,
    pending_changes: VecDeque<Value>,
}

impl std::fmt::Debug for P2pInbound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("P2pInbound")
            .field("failures", &self.failures.len())
            .field("recently_acked", &self.recently_acked.len())
            .field("pending_feeds", &self.pending_feeds.len())
            .field("pending_changes", &self.pending_changes.len())
            .finish_non_exhaustive()
    }
}

impl P2pInbound {
    pub fn new(state: AppState, manager: Arc<PluginHostManager>, node: Arc<P2pHandle>) -> Self {
        Self {
            state,
            manager,
            node,
            failures: HashMap::new(),
            recently_acked: VecDeque::new(),
            recently_acked_set: HashSet::new(),
            pending_feeds: VecDeque::new(),
            pending_feed_keys: HashSet::new(),
            pending_changes: VecDeque::new(),
        }
    }

    pub async fn run(mut self) {
        // Subscribe before draining so a frame landing in between is not missed.
        let mut events = self.node.subscribe_events();
        self.drain().await;
        let mut ticker = tokio::time::interval_at(tokio::time::Instant::now() + INBOX_DRAIN_EVERY, INBOX_DRAIN_EVERY);
        let mut last_lagged_drain: Option<tokio::time::Instant> = None;
        loop {
            tokio::select! {
                received = events.recv() => match received {
                    Ok(line) => {
                        let Ok(frame) = serde_json::from_str::<Value>(&line) else { continue };
                        let frame_type = frame.get("type").and_then(Value::as_str);
                        if frame_type == Some("mailbox") || frame_type == Some("feed") {
                            self.handle(frame, true).await;
                        } else if frame_type == Some("change") {
                            self.handle_change(frame).await;
                        } else if frame_type == Some("signal") {
                            // No mailbox item to ack: signaling is live only, so a package that missed it just misses the ring.
                            let _ = self.manager.dispatch_p2p_frame(&frame).await;
                        }
                    }
                    Err(RecvError::Lagged(dropped)) => {
                        if last_lagged_drain.is_some_and(|at| at.elapsed() < LAGGED_DRAIN_MIN_GAP) {
                            warn!(dropped, "P2P inbound lagged again; drain skipped (just ran)");
                            continue;
                        }
                        warn!(dropped, "P2P inbound lagged; draining mailbox inbox and feeds");
                        last_lagged_drain = Some(tokio::time::Instant::now());
                        self.drain().await;
                    }
                    Err(RecvError::Closed) => break,
                },
                _ = self.state.package_refresh.notified() => {
                    info!("package runtime changed; draining P2P inbox for the new owners");
                    self.drain().await;
                }
                _ = ticker.tick() => self.drain().await,
            }
        }
    }

    /// Replays un-acked inbox entries, retries failed feeds, and catches up declared feed subscriptions.
    pub async fn drain(&mut self) {
        let mut apps = self.manager.mailbox_apps().await;
        apps.insert(workflow_relay::DAGENT_APP.to_string());
        apps.extend(crate::agent_mesh::mailbox_apps().map(str::to_string));
        let mut replayed = 0usize;
        for app in apps {
            for item in self.node.mailbox_inbox_list(&app, INBOX_DRAIN_LIMIT) {
                let field = |key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                let frame = json!({
                    "type": "mailbox",
                    "app": field("app"),
                    "msg_type": field("msg_type"),
                    "id": field("id"),
                    "payload": field("payload"),
                    "sender": field("sender"),
                });
                if self.handle(frame, false).await {
                    replayed += 1;
                }
            }
        }
        let pending_count = self.pending_feeds.len();
        for _ in 0..pending_count {
            let Some(frame) = self.pending_feeds.pop_front() else { break };
            let key = frame_key(&frame);
            self.pending_feed_keys.remove(&key);
            if self.handle(frame, false).await {
                replayed += 1;
            }
        }
        let pending_changes = self.pending_changes.len();
        for _ in 0..pending_changes {
            let Some(frame) = self.pending_changes.pop_front() else { break };
            if self.handle_change(frame).await {
                replayed += 1;
            }
        }
        replayed += self.sync_feeds().await;
        if replayed > 0 {
            info!(replayed, "P2P inbound replayed pending mailbox and feed items");
        }
    }

    /// Subscribes to feeds declared by loaded packages (`p2p-feeds` extension) and replays unseen feed events.
    pub async fn sync_feeds(&mut self) -> usize {
        let packages = self.manager.loaded_packages().await;
        let contacts = self.node.contact_ids().await;
        let mut replayed = 0usize;
        for pkg in packages {
            if !pkg.permissions.p2p || pkg.permissions.feeds.is_empty() {
                continue;
            }
            let Ok(raw) = self.manager.dispatch_extension(&pkg.slug, "p2p-feeds", "list", "{}").await else {
                continue;
            };
            let Ok(parsed) = serde_json::from_str::<Value>(&raw) else { continue };
            let Some(feeds) = parsed.get("feeds").and_then(Value::as_array) else { continue };
            for item in feeds {
                let Some(app) = item.get("app").and_then(Value::as_str) else { continue };
                let Some(feed_id) = item.get("feed_id").and_then(Value::as_str) else { continue };
                if !pkg.permissions.receives_feed(app) || feed_id.is_empty() {
                    continue;
                }
                if let Err(error) = self.node.feed_subscribe(feed_id, &contacts).await {
                    warn!(slug = %pkg.slug, app, feed_id, %error, "Failed subscribing to package feed");
                }
                for entry in self.node.feed_inventory(feed_id) {
                    let Some(event_id) = entry.get("event_id").and_then(Value::as_str) else { continue };
                    let key = (app.to_string(), event_id.to_string());
                    if self.recently_acked_set.contains(&key)
                        || self.pending_feed_keys.contains(&key)
                        || self.is_dead_letter(&key).await
                    {
                        continue;
                    }
                    if let Some(frame) = self.node.feed_get_frame(feed_id, event_id)
                        && self.handle(frame, false).await
                    {
                        replayed += 1;
                    }
                }
            }
        }
        replayed
    }

    async fn is_dead_letter(&self, key: &MailboxKey) -> bool {
        let Some(pool) = self.state.pool().await else {
            return false;
        };
        sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS(SELECT 1 FROM p2p_mailbox_dead_letters WHERE app = ? AND item_id = ?)",
        )
        .bind(&key.0)
        .bind(&key.1)
        .fetch_one(pool.inner())
        .await
        .unwrap_or(0)
            != 0
    }

    /// Delivers one frame; returns whether it was acked/settled.
    pub async fn handle(&mut self, frame: Value, live: bool) -> bool {
        let is_feed = frame.get("type").and_then(Value::as_str) == Some("feed");
        let key = frame_key(&frame);
        if key.0.is_empty() || key.1.is_empty() {
            return false;
        }
        // The drain may already have handled a frame that was also queued on the live stream.
        if live && self.recently_acked_set.contains(&key) {
            return false;
        }

        // A mailbox frame nobody owns stays in the node inbox: acking it here loses it for a package that loads later.
        if !is_feed && !self.has_owner(&frame).await {
            return false;
        }
        let mesh = if !is_feed {
            workflow_relay::handle_inbound(&self.state, &frame).await;
            crate::agent_mesh::handle_inbound(&self.state, &frame).await
        } else {
            Ok(())
        };
        match self.manager.dispatch_p2p_frame(&frame).await.and_then(|_| mesh) {
            Ok(_) => {
                self.failures.remove(&key);
                self.pending_feed_keys.remove(&key);
            }
            Err(error) => {
                if !self.park_if_exhausted(&key, &frame, &error).await {
                    if is_feed && self.pending_feed_keys.insert(key) {
                        self.pending_feeds.push_back(frame);
                    }
                    return false;
                }
                self.pending_feed_keys.remove(&key);
            }
        }
        if !is_feed {
            self.node.mailbox_inbox_ack(&key.0, &key.1);
        }
        self.remember_acked(key);
        true
    }

    /// Delivers a doc `change` frame to its owning package; guest failure queues it for replay on `drain()`.
    async fn handle_change(&mut self, frame: Value) -> bool {
        let topic = frame.get("topic").and_then(Value::as_str).unwrap_or_default();
        if topic.is_empty() {
            return false;
        }
        match self.manager.dispatch_p2p_frame(&frame).await {
            Ok(_) => true,
            Err(_) => {
                if self.pending_changes.len() >= RECENTLY_ACKED_CAP {
                    self.pending_changes.pop_front();
                }
                self.pending_changes.push_back(frame);
                false
            }
        }
    }

    /// Whether a live handler exists for this frame: a loaded package, the core handover relay or the agent mesh.
    async fn has_owner(&self, frame: &Value) -> bool {
        let app = frame.get("app").and_then(Value::as_str).unwrap_or_default();
        if app == workflow_relay::DAGENT_APP || crate::agent_mesh::mailbox_apps().contains(&app) {
            return true;
        }
        !self.manager.mailbox_owners(app).await.is_empty()
    }

    fn remember_acked(&mut self, key: MailboxKey) {
        if self.recently_acked_set.insert(key.clone()) {
            self.recently_acked.push_back(key);
        }
        while self.recently_acked.len() > RECENTLY_ACKED_CAP {
            if let Some(old) = self.recently_acked.pop_front() {
                self.recently_acked_set.remove(&old);
            }
        }
    }

    /// Counts a failure; after `MAX_ITEM_FAILURES` spanning `PARK_AFTER_SECS` the frame moves to
    /// `p2p_mailbox_dead_letters` so it stops replaying. Returns whether it was parked (and may be acked).
    async fn park_if_exhausted(&mut self, key: &MailboxKey, frame: &Value, error: &str) -> bool {
        let now = chrono::Utc::now().timestamp();
        let entry = self.failures.entry(key.clone()).or_insert((0, now));
        entry.0 += 1;
        let (failures, first) = *entry;
        if failures < MAX_ITEM_FAILURES || now - first < PARK_AFTER_SECS {
            return false;
        }
        let Some(pool) = self.state.pool().await else {
            return false;
        };
        let payload = frame.get("payload").and_then(Value::as_str).unwrap_or_default();
        let mut cut = payload.len().min(DEAD_LETTER_PAYLOAD_MAX);
        while !payload.is_char_boundary(cut) {
            cut -= 1;
        }
        let truncate = |value: Option<&str>, max: usize| value.map(|v| v.chars().take(max).collect::<String>());
        let stored = sqlx::query(
            "INSERT INTO p2p_mailbox_dead_letters
             (app, item_id, msg_type, sender, payload, payload_truncated, error, failures, first_failed_at, parked_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, datetime(?, 'unixepoch'), datetime('now'))",
        )
        .bind(&key.0)
        .bind(&key.1)
        .bind(truncate(frame.get("msg_type").and_then(Value::as_str), 64))
        .bind(truncate(frame.get("sender").and_then(Value::as_str), 64))
        .bind(&payload[..cut])
        .bind(cut < payload.len())
        .bind(error.chars().take(2000).collect::<String>())
        .bind(i64::from(failures))
        .bind(first)
        .execute(pool.inner())
        .await;
        if let Err(store_error) = stored {
            // Without the dead letter the item must stay in the inbox, or it would be lost.
            warn!(app = %key.0, id = %key.1, %store_error, "Could not park failing mailbox item");
            return false;
        }
        self.failures.remove(key);
        error!(app = %key.0, id = %key.1, failures, %error, "Parked mailbox item in p2p_mailbox_dead_letters");
        true
    }
}

fn frame_key(frame: &Value) -> MailboxKey {
    let field = |key: &str| frame.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let is_feed = frame.get("type").and_then(Value::as_str) == Some("feed");
    let id = if is_feed {
        let event_id = field("event_id");
        if event_id.is_empty() { field("id") } else { event_id }
    } else {
        field("id")
    };
    (field("app"), id)
}

fn sorted_subdirectories(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut dirs = entries
        .flatten()
        .filter_map(|entry| entry.file_type().ok().filter(|ty| ty.is_dir()).map(|_| entry.path()))
        .collect::<Vec<_>>();
    dirs.sort();
    dirs
}

fn safe_package_path(package_dir: &Path, entry: &str) -> Option<PathBuf> {
    let entry = Path::new(entry);
    if entry.is_absolute() || entry.components().any(|component| !matches!(component, std::path::Component::Normal(_))) {
        return None;
    }
    Some(package_dir.join(entry))
}

#[cfg(test)]
fn parse_permissions(value: Option<&Value>) -> Result<PackagePermissions, String> {
    let manifest = match value {
        Some(v) => serde_json::json!({ "server": { "permissions": v } }),
        None => serde_json::json!({}),
    };
    PackagePermissions::from_manifest_value(&manifest)
}

#[cfg(test)]
mod tests {
    use super::{parse_permissions, safe_package_path};
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn manifest_permissions_are_deny_by_default_and_parse_known_fields() {
        let denied = parse_permissions(None).unwrap();
        assert!(!denied.db && !denied.kv && !denied.log && !denied.i18n);
        assert!(!denied.bus && !denied.p2p && !denied.licensing && !denied.core);
        assert!(denied.settings.is_empty() && denied.files.is_empty());

        let granted = parse_permissions(Some(&json!({
            "db": true,
            "files": [{"scope": "data", "access": "read"}],
            "p2p": {"mailboxes": ["dmarket"]}
        })))
        .unwrap();
        assert!(granted.db && granted.p2p);
        assert_eq!(granted.files.len(), 1);
        assert!(granted.receives_mailbox("dmarket", "dmarket"));

        let dispatch = parse_permissions(Some(&json!({
            "p2p": { "mailbox": ["dvault", "dvault-legacy"], "feeds": ["dmarket-catalog"] },
            "events": ["dmarket.*"]
        })))
        .unwrap();
        assert!(dispatch.receives_mailbox("dvault", "dvault-legacy"));
        assert!(!dispatch.receives_mailbox("dvault", "dchat"));
        assert!(!dispatch.receives_mailbox("dvault", "dmarket-catalog"));
        assert!(dispatch.receives_feed("dmarket-catalog"));
        assert!(!dispatch.receives_feed("dvault"));
        assert!(dispatch.subscribes_event("dmarket.order_paid"));
        assert!(!dispatch.subscribes_event("dchat.message"));
        assert!(parse_permissions(Some(&json!({"p2p": true}))).unwrap().receives_mailbox("dchat", "dchat"));
    }

    #[test]
    fn backend_paths_cannot_escape_package_directory() {
        assert!(safe_package_path(Path::new("plugins/demo"), "server/backend.wasm").is_some());
        assert!(safe_package_path(Path::new("plugins/demo"), "../other/backend.wasm").is_none());
    }
}

/// The `notify` hostcalls write through the same store as `POST /api/sdk/v1/notifications`.
struct HostNotify {
    state: AppState,
}

#[async_trait::async_trait]
impl dlabs_plugin_host::capabilities::notify::NotifySink for HostNotify {
    async fn send(&self, source: &str, payload_json: &str) -> Result<String, String> {
        let Some(pool) = self.state.pool().await else {
            return Err("notifications-unavailable".to_string());
        };
        let data: serde_json::Value =
            serde_json::from_str(payload_json).map_err(|e| format!("invalid payload: {e}"))?;
        match crate::sdk::notify::send_or_fail(&self.state, &pool, source, &data).await {
            Ok(record) => Ok(record
                .and_then(|r| r.get("id").and_then(|id| id.as_str()).map(ToString::to_string))
                .unwrap_or_default()),
            Err(crate::sdk::notify::NotifyError::Invalid(errors)) => {
                Err(errors.iter().map(|(k, m)| format!("{k}: {m}")).collect::<Vec<_>>().join("; "))
            }
            Err(error) => Err(error.to_string()),
        }
    }

    async fn stop_ringtone(&self) -> Result<(), String> {
        crate::os_notify::notifier().stop_ringtone();
        Ok(())
    }
}
