use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use sqlx::{Column, Row};
use tempfile::NamedTempFile;

use crate::case::ContractCase;
use crate::error::ContractError;
use crate::matcher::match_json;
use dlabs_db::DbPool;

/// Target backend for running contract tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Laravel,
    Rust,
    Both,
}

impl Target {
    pub fn from_str_name(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "laravel" => Some(Target::Laravel),
            "rust" => Some(Target::Rust),
            "both" => Some(Target::Both),
            _ => None,
        }
    }
}

/// Summary report of contract test execution.
#[derive(Debug, Clone, Default)]
pub struct RunReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub failures: Vec<CaseFailure>,
}

#[derive(Debug, Clone)]
pub struct CaseFailure {
    pub file: PathBuf,
    pub name: String,
    pub target: String,
    pub message: String,
}

impl RunReport {
    pub fn print_summary(&self) {
        println!("============================================================");
        println!("DLabsOS Parity Contract Test Suite");
        println!("============================================================");
        println!(
            "Total cases: {} | Passed: {} | Failed: {}",
            self.total, self.passed, self.failed
        );
        println!();

        if !self.failures.is_empty() {
            println!("Failures:");
            for f in &self.failures {
                println!(
                    "  [FAIL] {} ({}) on target [{}]:",
                    f.name,
                    f.file.display(),
                    f.target
                );
                for line in f.message.lines() {
                    println!("         {line}");
                }
                println!();
            }
        } else {
            println!("All contract test cases passed successfully!");
        }
    }
}

/// Manages a background Laravel test server instance.
#[derive(Debug)]
pub struct LaravelServer {
    child: Child,
    port: u16,
    template_db: NamedTempFile,
    active_db: NamedTempFile,
    db_pool: DbPool,
    workspace_root: PathBuf,
}

impl LaravelServer {
    pub async fn start(workspace_root: &Path, port: Option<u16>) -> Result<Self, ContractError> {
        let port = port.unwrap_or_else(get_ephemeral_port);
        let template_db = NamedTempFile::new().map_err(ContractError::Io)?;
        let active_db = NamedTempFile::new().map_err(ContractError::Io)?;

        // Initialize template database with schema
        let template_pool = DbPool::connect(template_db.path()).await?;
        let schema_path = workspace_root.join("tests/contract/schema/legacy.sql");
        if schema_path.is_file() {
            let schema_sql = std::fs::read_to_string(&schema_path)?;
            template_pool.execute_script(&schema_sql).await?;
        }
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(template_pool.inner())
            .await;
        template_pool.close().await;

        // Copy template to active
        std::fs::copy(template_db.path(), active_db.path())?;

        let db_pool = DbPool::connect(active_db.path()).await?;

        println!("Starting Laravel contract test server on port {port}...");

        let php_bin = resolve_php_binary();
        let server_script = workspace_root
            .join("vendor/laravel/framework/src/Illuminate/Foundation/resources/server.php");

        // Spawn PHP CLI development server
        let child = if server_script.is_file() {
            Command::new(&php_bin)
                .args([
                    "-S",
                    &format!("127.0.0.1:{port}"),
                    &server_script.to_string_lossy(),
                ])
                .current_dir(workspace_root.join("public"))
                .env("DB_DATABASE", active_db.path())
                .env("BROADCAST_CONNECTION", "log")
                .env("UNSPLASH_ACCESS_KEY", "")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()?
        } else {
            Command::new(&php_bin)
                .args([
                    "artisan",
                    "serve",
                    "--no-reload",
                    "--host=127.0.0.1",
                    &format!("--port={port}"),
                ])
                .current_dir(workspace_root)
                .env("DB_DATABASE", active_db.path())
                .env("BROADCAST_CONNECTION", "log")
                .env("UNSPLASH_ACCESS_KEY", "")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()?
        };

        let server = Self {
            child,
            port,
            template_db,
            active_db,
            db_pool,
            workspace_root: workspace_root.to_path_buf(),
        };

        server.wait_until_ready().await?;
        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn pool(&self) -> &DbPool {
        &self.db_pool
    }

    pub async fn reset_database(
        &mut self,
        fixture_path: Option<&str>,
        rust_server: Option<&RustServer>,
    ) -> Result<(), ContractError> {
        let mut rust_guard = if let Some(rs) = rust_server {
            Some(rs.db_holder.write().await)
        } else {
            None
        };

        if let Some(guard) = rust_guard.as_mut()
            && let Some(p) = guard.take()
        {
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(p.inner())
                .await;
            p.close().await;
        }

        // Reset active database from template
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(self.db_pool.inner())
            .await;
        self.db_pool.close().await;

        std::fs::copy(self.template_db.path(), self.active_db.path())?;
        let _ = std::fs::remove_file(format!("{}-wal", self.active_db.path().display()));
        let _ = std::fs::remove_file(format!("{}-shm", self.active_db.path().display()));

        if let Some(fixture) = fixture_path {
            let p = self
                .workspace_root
                .join("tests/contract/fixtures")
                .join(fixture);
            if p.is_file() {
                let fixture_sql = std::fs::read_to_string(&p)?;
                let temp_pool = DbPool::connect(self.active_db.path()).await?;
                temp_pool.execute_script(&fixture_sql).await?;
                let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                    .execute(temp_pool.inner())
                    .await;
                temp_pool.close().await;
            }
        }

        self.db_pool = DbPool::connect(self.active_db.path()).await?;
        if let Some(guard) = rust_guard.as_mut() {
            **guard = Some(self.db_pool.clone());
        }
        Ok(())
    }

    async fn wait_until_ready(&self) -> Result<(), ContractError> {
        let client = reqwest::Client::new();
        let up_url = format!("http://127.0.0.1:{}/up", self.port);
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(10) {
            if let Ok(res) = client.get(&up_url).send().await
                && res.status().is_success()
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        Err(ContractError::Server(format!(
            "Timed out waiting for test server on port {}",
            self.port
        )))
    }
}

impl Drop for LaravelServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let path = self.active_db.path();
        let _ = std::fs::remove_file(format!("{}-wal", path.display()));
        let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    }
}

/// Manages an in-process Rust Axum server with Stranglers and middleware.
#[derive(Debug)]
pub struct RustServer {
    port: u16,
    _handle: tokio::task::JoinHandle<()>,
    pub db_holder: Arc<tokio::sync::RwLock<Option<DbPool>>>,
}

impl RustServer {
    pub async fn start(
        workspace_root: &Path,
        port: Option<u16>,
        _legacy_port: u16,
        db_pool: Option<DbPool>,
    ) -> Result<Self, ContractError> {
        let port = port.unwrap_or_else(get_ephemeral_port);
        let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}"))
            .await
            .map_err(ContractError::Io)?;

        let db_holder = Arc::new(tokio::sync::RwLock::new(db_pool));
        let state = dlabs_http::AppState::new()
            .with_db_holder(db_holder.clone())
            .with_workspace_root(workspace_root.to_path_buf());

        let app = dlabs_http::create_app(state);
        let handle = tokio::spawn(async move {
            let _ = dlabs_http::run_server(listener, app).await;
        });

        let server = Self {
            port,
            _handle: handle,
            db_holder,
        };

        server.wait_until_ready().await?;
        println!("Started Rust contract test server on port {port}...");
        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    async fn wait_until_ready(&self) -> Result<(), ContractError> {
        let client = reqwest::Client::new();
        let up_url = format!("http://127.0.0.1:{}/_core/up", self.port);
        let start = Instant::now();

        while start.elapsed() < Duration::from_secs(10) {
            if let Ok(res) = client.get(&up_url).send().await
                && res.status().is_success()
            {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        Err(ContractError::Server(format!(
            "Timed out waiting for Rust test server on port {}",
            self.port
        )))
    }
}

/// Runs a list of contract cases against the specified target.
pub async fn run_cases(
    workspace_root: &Path,
    cases: &[(PathBuf, ContractCase)],
    target: Target,
    port: Option<u16>,
) -> Result<RunReport, ContractError> {
    let mut report = RunReport::default();
    let client = reqwest::Client::new();

    let mut laravel_server = if target == Target::Laravel || target == Target::Both {
        Some(LaravelServer::start(workspace_root, port).await?)
    } else {
        None
    };

    let rust_server = if target == Target::Rust || target == Target::Both {
        let legacy_port = laravel_server.as_ref().map(|s| s.port()).unwrap_or(0);
        let pool = if let Some(s) = laravel_server.as_ref() {
            s.pool().clone()
        } else {
            let tmp_db = NamedTempFile::new().map_err(ContractError::Io)?;
            let pool = DbPool::connect(tmp_db.path()).await?;
            let schema_path = workspace_root.join("tests/contract/schema/legacy.sql");
            if schema_path.is_file() {
                let schema_sql = std::fs::read_to_string(&schema_path)?;
                pool.execute_script(&schema_sql).await?;
            }
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(pool.inner())
                .await;
            pool
        };
        Some(RustServer::start(workspace_root, None, legacy_port, Some(pool)).await?)
    } else {
        None
    };

    for (file, case) in cases {
        report.total += 1;
        let mut case_passed = true;

        if let Some(server) = &mut laravel_server
            && (target == Target::Laravel || target == Target::Both)
        {
            server.reset_database(case.fixture.as_deref(), rust_server.as_ref()).await?;

            if let Err(err_msg) =
                execute_case_against_server(&client, server.port(), server.pool(), case).await
            {
                case_passed = false;
                report.failures.push(CaseFailure {
                    file: file.clone(),
                    name: case.name.clone(),
                    target: "laravel".to_string(),
                    message: err_msg,
                });
            }
        }

        if let Some(r_server) = &rust_server
            && (target == Target::Rust || target == Target::Both)
        {
            if let Some(server) = &mut laravel_server {
                server.reset_database(case.fixture.as_deref(), rust_server.as_ref()).await?;
            }

            let pool = laravel_server.as_ref().map(|s| s.pool());
            if let Some(p) = pool
                && let Err(err_msg) =
                    execute_case_against_server(&client, r_server.port(), p, case).await
            {
                case_passed = false;
                report.failures.push(CaseFailure {
                    file: file.clone(),
                    name: case.name.clone(),
                    target: "rust".to_string(),
                    message: err_msg,
                });
            }
        }

        if case_passed {
            report.passed += 1;
            println!("  [PASS] {}", case.name);
        } else {
            report.failed += 1;
            println!("  [FAIL] {}", case.name);
        }
    }

    Ok(report)
}

async fn execute_case_against_server(
    client: &reqwest::Client,
    port: u16,
    pool: &DbPool,
    case: &ContractCase,
) -> Result<(), String> {
    let url = format!(
        "http://127.0.0.1:{}/{}",
        port,
        case.request.path.trim_start_matches('/')
    );

    let method = match case.request.method.to_uppercase().as_str() {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "PUT" => reqwest::Method::PUT,
        "PATCH" => reqwest::Method::PATCH,
        "DELETE" => reqwest::Method::DELETE,
        "HEAD" => reqwest::Method::HEAD,
        "OPTIONS" => reqwest::Method::OPTIONS,
        other => return Err(format!("Unsupported HTTP method: {other}")),
    };

    let mut req_builder = client.request(method, &url);

    let has_origin_override = case.request.headers.keys().any(|k| {
        let kl = k.to_ascii_lowercase();
        kl == "sec-fetch-site"
            || kl == "origin"
            || kl == "x-requested-with"
            || kl == "x-dlabsos-request"
    });

    let mut headers = HeaderMap::new();
    if !has_origin_override {
        headers.insert(
            HeaderName::from_static("sec-fetch-site"),
            HeaderValue::from_static("same-origin"),
        );
        headers.insert(
            HeaderName::from_static("x-requested-with"),
            HeaderValue::from_static("XMLHttpRequest"),
        );
    }

    for (k, v) in &case.request.headers {
        if v.is_empty() {
            // Explicit empty value overrides defaults and omits header
            continue;
        }
        if let (Ok(h_name), Ok(h_val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            headers.insert(h_name, h_val);
        }
    }

    req_builder = req_builder.headers(headers);

    if let Some(body) = &case.request.body {
        match body {
            Value::String(s) => {
                req_builder = req_builder.body(s.clone());
            }
            _ => {
                req_builder = req_builder.json(body);
            }
        }
    }

    let response = req_builder.send().await.map_err(|e| e.to_string())?;

    let actual_status = response.status().as_u16();
    let actual_headers = response.headers().clone();
    let body_bytes = response.bytes().await.map_err(|e| e.to_string())?;

    // 1. Status check
    if actual_status != case.expect.status {
        return Err(format!(
            "Status mismatch: expected {}, got {}. Body: {}",
            case.expect.status,
            actual_status,
            String::from_utf8_lossy(&body_bytes)
        ));
    }

    // 2. Header assertions
    if let Some(expected_headers) = &case.expect.headers {
        for (k, v) in expected_headers {
            let actual_val = actual_headers
                .get(k)
                .and_then(|h| h.to_str().ok())
                .unwrap_or_default();
            if !actual_val.contains(v) {
                return Err(format!(
                    "Header '{k}' mismatch: expected to contain '{v}', got '{actual_val}'"
                ));
            }
        }
    }

    // 3. Body contains assertions
    if let Some(substrings) = &case.expect.body_contains {
        let body_str = String::from_utf8_lossy(&body_bytes);
        for sub in substrings {
            if !body_str.contains(sub) {
                return Err(format!(
                    "Expected body to contain '{sub}', but was not found in: {body_str}"
                ));
            }
        }
    }

    // 4. JSON body check
    if let Some(expected_json) = &case.expect.json {
        let actual_json: Value = serde_json::from_slice(&body_bytes).map_err(|e| {
            format!(
                "Failed to parse response body as JSON: {e}. Raw body: {}",
                String::from_utf8_lossy(&body_bytes)
            )
        })?;

        match_json(expected_json, &actual_json, case.expect.unordered)
            .map_err(|e| format!("JSON match failure: {e}"))?;
    }

    // 3. Database assertions
    for (i, db_assert) in case.expect.db.iter().enumerate() {
        let rows = sqlx::query(&db_assert.sql)
            .fetch_all(pool.inner())
            .await
            .map_err(|e| format!("DB query #{i} failed: {e}"))?;

        let mut actual_rows = Vec::new();
        for row in rows {
            let mut row_map = serde_json::Map::new();
            for col in row.columns() {
                let name = col.name();
                let val: Value = if let Ok(v) = row.try_get::<i64, _>(name) {
                    Value::Number(v.into())
                } else if let Ok(v) = row.try_get::<f64, _>(name) {
                    serde_json::Number::from_f64(v)
                        .map(Value::Number)
                        .unwrap_or(Value::Null)
                } else if let Ok(v) = row.try_get::<String, _>(name) {
                    // Try parsing as json if string
                    if let Ok(parsed) = serde_json::from_str(&v) {
                        parsed
                    } else {
                        Value::String(v)
                    }
                } else if let Ok(v) = row.try_get::<bool, _>(name) {
                    Value::Bool(v)
                } else {
                    Value::Null
                };
                row_map.insert(name.to_string(), val);
            }
            actual_rows.push(Value::Object(row_map));
        }

        let expected_rows_val = serde_json::to_value(&db_assert.rows)
            .map_err(|e| format!("Failed to serialize expected rows: {e}"))?;
        let actual_rows_val = Value::Array(actual_rows);

        match_json(&expected_rows_val, &actual_rows_val, case.expect.unordered)
            .map_err(|e| format!("DB assertion #{i} mismatch: {e}"))?;
    }

    // 4. Broadcast assertions (stubbed until P1.10)
    if !case.expect.broadcast.is_empty() {
        // Stubbed until P1.10 per specification
    }

    Ok(())
}

fn get_ephemeral_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map(|addr| addr.port())
        .unwrap_or(15990)
}

fn resolve_php_binary() -> PathBuf {
    if let Ok(php_env) = std::env::var("PHP_BINARY") {
        let p = PathBuf::from(php_env);
        if p.is_file() {
            return p;
        }
    }
    for candidate in [
        "/opt/homebrew/opt/php@8.5/bin/php",
        "/opt/homebrew/bin/php",
        "/usr/local/bin/php",
        "/usr/bin/php",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("php")
}
