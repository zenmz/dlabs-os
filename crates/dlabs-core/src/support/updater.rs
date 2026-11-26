//! Node update via git (upstream `App\Support\Updater`): fetch, then fast-forward only; repos with unsaved work or
//! diverged history are skipped and reported, never forced.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::process::Command;

pub const STATE_CURRENT: &str = "current";
pub const STATE_BEHIND: &str = "behind";
pub const STATE_UPDATED: &str = "updated";
pub const STATE_SKIPPED: &str = "skipped";

/// Settings keys shared with the System Center screen and the CLI.
pub const LAST_RUN_KEY: &str = "updater_last_run";
pub const AUTO_KEY: &str = "updater_auto";

/// How many `git fetch` run at once: the git server refuses some simultaneous SSH connections.
const FETCH_CONCURRENCY: usize = 6;

/// One git clone composing this install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoRef {
    pub name: String,
    pub path: String,
}

/// State of one repo; `state` uses machine vocabulary (current/behind/skipped/updated).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoStatus {
    pub name: String,
    pub path: String,
    pub state: String,
    pub behind: u64,
    pub reason: Option<String>,
    pub incoming: Vec<String>,
    pub fetched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyResult {
    pub repos: Vec<RepoStatus>,
    pub changed: Vec<String>,
}

/// Git clones of this install: the core checkout plus each package folder holding its own repo; a bundled install has none.
pub fn repo_inventory(core_root: &Path, package_roots: &[PathBuf]) -> Vec<RepoRef> {
    // A submodule leaves `.git` as a pointer FILE, so test existence, not is_dir.
    let is_repo = |path: &Path| path.join(".git").exists();
    let mut repos = Vec::new();
    if is_repo(core_root) {
        repos.push(RepoRef { name: "core".into(), path: core_root.to_string_lossy().into_owned() });
    }
    let mut roots: Vec<&PathBuf> = Vec::new();
    for root in package_roots {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    for (dir, label) in [("plugins", "plugin"), ("widgets", "widget")] {
        for root in &roots {
            let Ok(entries) = std::fs::read_dir(root.join(dir)) else { continue };
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            paths.sort();
            for path in paths.into_iter().filter(|p| is_repo(p)) {
                let name = format!("{label}:{}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
                if !repos.iter().any(|r: &RepoRef| r.name == name) {
                    repos.push(RepoRef { name, path: path.to_string_lossy().into_owned() });
                }
            }
        }
    }
    repos
}

/// The one place that asks git about a clone.
#[derive(Debug, Clone)]
pub struct GitRepo {
    pub path: PathBuf,
}

impl GitRepo {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    async fn run(&self, args: &[&str], timeout: Duration) -> Option<std::process::Output> {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&self.path).kill_on_drop(true);
        tokio::time::timeout(timeout, cmd.output()).await.ok()?.ok()
    }

    async fn ok(&self, args: &[&str], timeout: Duration) -> bool {
        self.run(args, timeout).await.is_some_and(|o| o.status.success())
    }

    async fn output(&self, args: &[&str]) -> Option<String> {
        let out = self.run(args, Duration::from_secs(60)).await?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Retries once: many parallel fetches make the server refuse some SSH connections, which looks like a dead remote.
    pub async fn fetch(&self) -> bool {
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            if self.ok(&["fetch", "--prune"], Duration::from_secs(120)).await {
                return true;
            }
        }
        false
    }

    /// Current branch, or `None` when HEAD is detached.
    pub async fn branch(&self) -> Option<String> {
        self.output(&["symbolic-ref", "--quiet", "--short", "HEAD"]).await.filter(|b| !b.is_empty())
    }

    /// Upstream tracking-branch commit, or `None` when the branch tracks nothing.
    pub async fn upstream(&self) -> Option<String> {
        self.output(&["rev-parse", "@{u}"]).await
    }

    pub async fn behind(&self) -> u64 {
        self.output(&["rev-list", "--count", "HEAD..@{u}"]).await.and_then(|c| c.parse().ok()).unwrap_or(0)
    }

    /// HEAD is an ancestor of upstream: the only state safe to pull automatically.
    pub async fn fast_forwardable(&self) -> bool {
        self.ok(&["merge-base", "--is-ancestor", "HEAD", "@{u}"], Duration::from_secs(60)).await
    }

    pub async fn fast_forward(&self) -> bool {
        self.ok(&["merge", "--ff-only", "@{u}"], Duration::from_secs(120)).await
    }

    /// `abbrev-hash subject` lines for commits not yet here.
    pub async fn incoming(&self, limit: usize) -> Vec<String> {
        let max = format!("--max-count={limit}");
        self.output(&["log", "--oneline", &max, "HEAD..@{u}"])
            .await
            .map(|log| log.lines().filter(|l| !l.is_empty()).map(str::to_string).collect())
            .unwrap_or_default()
    }

    /// Reason this clone holds work that exists nowhere else (uncommitted changes or unpushed commits), else `None`.
    pub async fn pending_work(&self) -> Option<String> {
        if !self.path.join(".git").exists() {
            return None;
        }
        let Some(status) = self.output(&["status", "--porcelain"]).await else {
            return Some("git cannot inspect its contents".into());
        };
        if !status.is_empty() {
            return Some("uncommitted changes".into());
        }
        match self.output(&["log", "--branches", "--not", "--remotes", "--oneline"]).await {
            None => Some("git cannot inspect its contents".into()),
            Some(unpushed) if !unpushed.is_empty() => Some("unpushed commits".into()),
            Some(_) => None,
        }
    }
}

/// Inspects and fast-forwards the given repos.
#[derive(Debug, Clone)]
pub struct Updater {
    repos: Vec<RepoRef>,
}

impl Updater {
    pub fn new(repos: Vec<RepoRef>) -> Self {
        Self { repos }
    }

    /// Repo list without touching git, so the screen can draw rows first.
    pub fn repos(&self) -> &[RepoRef] {
        &self.repos
    }

    /// Inspects without changing anything; `fetch = false` answers from refs already on disk (no network).
    pub async fn check(&self, only: Option<&str>, fetch: bool) -> Vec<RepoStatus> {
        let selected: Vec<&RepoRef> = self.repos.iter().filter(|r| only.is_none_or(|o| o == r.name)).collect();
        let mut fetched = Vec::with_capacity(selected.len());
        if fetch {
            for wave in selected.chunks(FETCH_CONCURRENCY) {
                let results = join_all(wave.iter().map(|r| {
                    let path = r.path.clone();
                    async move { GitRepo::new(path).fetch().await }
                }))
                .await;
                fetched.extend(results);
            }
        } else {
            fetched.resize(selected.len(), false);
        }
        let mut report = Vec::with_capacity(selected.len());
        for (repo, ok) in selected.into_iter().zip(fetched) {
            report.push(inspect(repo, ok, fetch).await);
        }
        report
    }

    /// State of ONE repo; `None` when this install has no repo by that name.
    pub async fn check_one(&self, name: &str, fetch: bool) -> Option<RepoStatus> {
        let repo = self.repos.iter().find(|r| r.name == name)?;
        let fetched = fetch && GitRepo::new(&repo.path).fetch().await;
        Some(inspect(repo, fetched, fetch).await)
    }

    /// Fast-forwards every repo that is behind; core goes last since the running code comes from it.
    pub async fn apply(&self, only: Option<&str>, dry_run: bool) -> ApplyResult {
        let mut statuses = self.check(only, true).await;
        statuses.sort_by_key(|s| s.name == "core");
        let mut repos = Vec::with_capacity(statuses.len());
        let mut changed = Vec::new();
        for mut status in statuses {
            if status.state == STATE_BEHIND && !dry_run {
                if GitRepo::new(&status.path).fast_forward().await {
                    status.state = STATE_UPDATED.into();
                    changed.push(status.name.clone());
                } else {
                    status.state = STATE_SKIPPED.into();
                    status.reason = Some("git merge --ff-only failed".into());
                }
            }
            repos.push(status);
        }
        ApplyResult { repos, changed }
    }
}

/// Rebuilds the workspace frontend bundle (`pnpm build`) after pulled code; `Ok(false)` when the root ships no `package.json`.
///
/// # Errors
/// pnpm is missing or the build fails (its output tail).
pub async fn build_frontend(root: &Path) -> Result<bool, String> {
    if !root.join("package.json").is_file() {
        return Ok(false);
    }
    let program = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let mut cmd = Command::new(program);
    cmd.arg("build").current_dir(root).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(600), cmd.output())
        .await
        .map_err(|_| "pnpm build timed out".to_string())?
        .map_err(|e| format!("pnpm build could not start: {e}"))?;
    if out.status.success() {
        return Ok(true);
    }
    let log = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).into_owned();
    let tail: Vec<&str> = log.lines().rev().take(20).collect();
    Err(tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
}

async fn join_all<F: Future<Output = bool> + Send + 'static>(futs: impl Iterator<Item = F>) -> Vec<bool> {
    let handles: Vec<_> = futs.map(tokio::spawn).collect();
    let mut out = Vec::with_capacity(handles.len());
    for handle in handles {
        out.push(handle.await.unwrap_or(false));
    }
    out
}

async fn inspect(repo: &RepoRef, fetched: bool, fetch_tried: bool) -> RepoStatus {
    let mut status = RepoStatus {
        name: repo.name.clone(),
        path: repo.path.clone(),
        state: STATE_CURRENT.into(),
        behind: 0,
        reason: None,
        incoming: Vec::new(),
        fetched,
    };
    let skip = |mut status: RepoStatus, reason: &str| {
        status.state = STATE_SKIPPED.into();
        status.reason = Some(reason.to_string());
        status
    };
    let git = GitRepo::new(&repo.path);
    if fetch_tried && !fetched {
        return skip(status, "repo unreachable (git fetch failed)");
    }
    if git.branch().await.is_none() {
        return skip(status, "HEAD is not on any branch");
    }
    if git.upstream().await.is_none() {
        return skip(status, "branch tracks no remote");
    }
    let behind = git.behind().await;
    if behind == 0 {
        return status;
    }
    if let Some(pending) = git.pending_work().await {
        return skip(status, &pending);
    }
    if !git.fast_forwardable().await {
        return skip(status, "history diverged: cannot fast-forward");
    }
    status.state = STATE_BEHIND.into();
    status.behind = behind;
    status.incoming = git.incoming(10).await;
    status
}
