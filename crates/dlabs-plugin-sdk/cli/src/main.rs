#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use sha2::{Digest, Sha256};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();

    if args.first().map(|s| s.as_str()) == Some("dlabs") {
        args.remove(0);
    }

    if args.is_empty() {
        print_help();
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "new" => handle_new(&args[1..]),
        "build" => handle_build(&args[1..]),
        "test" => handle_test(&args[1..]),
        "pack" => handle_pack(&args[1..]),
        "--help" | "-h" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        "--version" | "-V" => {
            println!("cargo-dlabs 0.1.0 (DLabsOS Plugin CLI)");
            ExitCode::SUCCESS
        }
        unknown => {
            eprintln!("Unknown command: '{unknown}'. Run 'cargo dlabs --help' for usage.");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!(
        r#"cargo-dlabs - DLabsOS Plugin Development Tool

USAGE:
    cargo dlabs <SUBCOMMAND>

SUBCOMMANDS:
    new <NAME>       Scaffold a new plugin package from template
    build            Build the package to WebAssembly (wasm32-wasip2)
    test             Run package unit and integration tests
    pack             Package into a valid .dlpkg release archive
    help, --help     Print this help message
    --version        Print version info
"#
    );
}

// ==========================================
// NEW
// ==========================================
fn handle_new(args: &[String]) -> ExitCode {
    if args.is_empty() {
        eprintln!("Error: Package name is required: cargo dlabs new <NAME>");
        return ExitCode::from(1);
    }

    let raw_name = &args[0];
    let slug = raw_name.to_lowercase().replace('_', "-");
    let studly_name = to_studly_case(&slug);

    let mut target_dir = PathBuf::from(&slug);
    let mut i = 1;
    while i < args.len() {
        if (args[i] == "--path" || args[i] == "--target-dir" || args[i] == "--dir")
            && i + 1 < args.len()
        {
            target_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }

    if target_dir.exists()
        && fs::read_dir(&target_dir)
            .map(|mut e| e.next().is_some())
            .unwrap_or(false)
    {
        eprintln!(
            "Error: Target directory '{}' already exists and is not empty.",
            target_dir.display()
        );
        return ExitCode::from(1);
    }

    if let Err(e) = fs::create_dir_all(&target_dir) {
        eprintln!("Error creating directory '{}': {e}", target_dir.display());
        return ExitCode::from(1);
    }

    let sdk_dep_spec = resolve_sdk_dependency(&target_dir);

    // Create folder structure
    let dirs = [
        target_dir.join("src"),
        target_dir.join("server").join("migrations"),
        target_dir.join("frontend").join("dist"),
        target_dir.join("frontend").join("lang"),
        target_dir.join("lang"),
        target_dir.join("tests"),
    ];
    for d in &dirs {
        if let Err(e) = fs::create_dir_all(d) {
            eprintln!("Error creating folder '{}': {e}", d.display());
            return ExitCode::from(1);
        }
    }

    // 1. manifest.json
    let manifest_json = format!(
        r#"{{
    "slug": "{slug}",
    "name": "{studly_name}",
    "backend": "{studly_name}",
    "version": "0.1.0",
    "compat": {{
        "min_kernel": "1.3.0"
    }},
    "description": "{studly_name} plugin package for DLabsOS",
    "icon": "box",
    "category": "utilities",
    "permissions": {{
        "db": true,
        "log": true,
        "bus": true
    }}
}}
"#
    );
    write_file(&target_dir.join("manifest.json"), &manifest_json);

    // 2. Cargo.toml
    let cargo_toml = format!(
        r#"[package]
name = "{slug}"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
dlabs-plugin-sdk = {sdk_dep_spec}
serde = {{ version = "1.0", features = ["derive"] }}
serde_json = "1.0"

[dev-dependencies]
dlabs-plugin-sdk = {sdk_dep_spec}
"#
    );
    write_file(&target_dir.join("Cargo.toml"), &cargo_toml);

    // 3. README.md
    let readme_md = format!(
        r#"# {studly_name} Plugin

A plugin package for DLabsOS.

## Development

```bash
# Run tests
cargo dlabs test

# Build wasm
cargo dlabs build

# Package release artifact
cargo dlabs pack
```
"#
    );
    write_file(&target_dir.join("README.md"), &readme_md);

    // 4. Migration: server/migrations/001_init.sql
    let migration_sql = format!(
        r#"CREATE TABLE IF NOT EXISTS {slug}_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
"#
    );
    write_file(
        &target_dir
            .join("server")
            .join("migrations")
            .join("001_init.sql"),
        &migration_sql,
    );

    // 5. Source: src/lib.rs
    let lib_rs = format!(
        r#"use dlabs_plugin_sdk::prelude::*;
use serde::{{Deserialize, Serialize}};

#[derive(Debug, Serialize, Deserialize)]
pub struct Item {{
    pub id: i64,
    pub title: String,
}}

#[derive(Debug, Deserialize)]
pub struct CreateItemRequest {{
    pub title: String,
}}

fn list_items(_req: Request) -> Result<Response, ApiError> {{
    let rows = db::query("SELECT id, title FROM {slug}_items ORDER BY id DESC;", &[])
        .map_err(|e| ApiError::internal("db.query_failed", e))?;

    let items: Vec<Item> = rows
        .into_iter()
        .map(|r| Item {{
            id: r.values.first().and_then(|v| v.parse().ok()).unwrap_or(0),
            title: r.values.get(1).cloned().unwrap_or_default(),
        }})
        .collect();

    Ok(Response::json(&items))
}}

fn create_item(Json(payload): Json<CreateItemRequest>) -> Result<Response, ApiError> {{
    if payload.title.trim().is_empty() {{
        return Err(ApiError::unprocessable(
            "validation.title_required",
            "Title cannot be empty",
        ));
    }}

    let title = payload.title.trim();
    db::execute("INSERT INTO {slug}_items (title) VALUES (?);", &[title])
        .map_err(|e| ApiError::internal("db.insert_failed", e))?;

    log::info(&format!("Created item: {{title}}"));
    let event_payload = serde_json::json!({{"title": title}}).to_string();
    bus::publish("{slug}_item_created", &event_payload)
        .map_err(|e| ApiError::internal("bus.publish_failed", e))?;

    Ok(Response::json(&serde_json::json!({{
        "status": "ok",
        "title": title
    }})))
}}

fn echo_tool(input_json: &str) -> Result<String, String> {{
    log::info("MCP echo tool called");
    Ok(serde_json::json!({{"echo": input_json}}).to_string())
}}

fn cleanup_job(payload_json: &str) -> Result<String, String> {{
    log::info(&format!("Running cleanup job with payload: {{payload_json}}"));
    Ok(serde_json::json!({{"status": "cleaned"}}).to_string())
}}

pub fn package() -> Package {{
    let mut router = Router::new();
    router.get("/items", list_items);
    router.post("/items", create_item);

    Package::new()
        .router(router)
        .mcp_tool("echo", "Echo input back", echo_tool)
        .job("cleanup", cleanup_job)
}}

export_package!(package);
"#
    );
    write_file(&target_dir.join("src").join("lib.rs"), &lib_rs);

    // 6. Test: tests/integration_test.rs
    let test_rs = format!(
        r#"use dlabs_plugin_sdk::prelude::*;

#[test]
fn test_package_routes() {{
    let pkg = {slug_ident}::package();
    let req = Request::get("/items");
    let res = pkg.dispatch(req);
    assert_eq!(res.status, 200);
}}

#[test]
fn test_mcp_tool() {{
    let pkg = {slug_ident}::package();
    let tools = pkg.list_mcp_tools();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "echo");

    let res = pkg.call_mcp_tool("echo", "{{\"hello\":\"world\"}}");
    assert!(!res.is_error);
    assert!(res.content.contains("hello"));
}}

#[test]
fn test_job() {{
    let pkg = {slug_ident}::package();
    let res = pkg.run_job("cleanup", "{{}}");
    assert!(res.is_ok());
}}
"#,
        slug_ident = slug.replace('-', "_")
    );
    write_file(
        &target_dir.join("tests").join("integration_test.rs"),
        &test_rs,
    );

    // 7. Frontend placeholder assets
    write_file(
        &target_dir.join("frontend").join("dist").join("main.js"),
        &format!("console.log('{studly_name} plugin loaded');\n"),
    );
    write_file(
        &target_dir.join("frontend").join("dist").join("style.css"),
        "/* styles */\n",
    );
    write_file(
        &target_dir.join("frontend").join("lang").join("en.json"),
        &format!("{{\"{slug}\": {{\"title\": \"{studly_name}\"}}}}\n"),
    );
    write_file(
        &target_dir.join("lang").join("en.json"),
        &format!("{{\"{slug}\": {{\"welcome\": \"Welcome to {studly_name}\"}}}}\n"),
    );
    write_file(&target_dir.join(".gitignore"), "/target\n*.dlpkg\n");

    println!(
        "Scaffolded plugin package '{slug}' in '{}'.",
        target_dir.display()
    );
    println!("Run:");
    println!("    cd {}", target_dir.display());
    println!("    cargo dlabs test");
    println!("    cargo dlabs pack");

    ExitCode::SUCCESS
}

fn write_file(path: &Path, content: &str) {
    if let Err(e) = fs::write(path, content) {
        eprintln!("Failed to write file '{}': {e}", path.display());
    }
}

fn to_studly_case(s: &str) -> String {
    s.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut c = part.chars();
            match c.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + c.as_str(),
            }
        })
        .collect()
}

fn resolve_sdk_dependency(target_dir: &Path) -> String {
    if let Ok(p) = std::env::var("DLABS_PLUGIN_SDK_PATH") {
        return format!(r#"{{ path = "{}" }}"#, p.replace('\\', "/"));
    }

    // Try finding crates/dlabs-plugin-sdk by walking up from current directory
    if let Ok(curr) = std::env::current_dir() {
        let mut check = curr.clone();
        for _ in 0..6 {
            let candidate = check.join("crates").join("dlabs-plugin-sdk");
            if candidate.join("Cargo.toml").exists() {
                let canon = candidate.canonicalize().unwrap_or(candidate);
                return format!(
                    r#"{{ path = "{}" }}"#,
                    canon.display().to_string().replace('\\', "/")
                );
            }
            if !check.pop() {
                break;
            }
        }
    }

    // Try finding crates/dlabs-plugin-sdk by walking up from current executable
    if let Ok(exe) = std::env::current_exe() {
        let mut check = exe.clone();
        for _ in 0..6 {
            let candidate = check.join("crates").join("dlabs-plugin-sdk");
            if candidate.join("Cargo.toml").exists() {
                let canon = candidate.canonicalize().unwrap_or(candidate);
                return format!(
                    r#"{{ path = "{}" }}"#,
                    canon.display().to_string().replace('\\', "/")
                );
            }
            if !check.pop() {
                break;
            }
        }
    }

    // Fallback to relative or version
    let _ = target_dir;
    "{ version = \"0.1.0\" }".to_string()
}

// ==========================================
// BUILD
// ==========================================
fn handle_build(args: &[String]) -> ExitCode {
    let mut release = true;
    for arg in args {
        if arg == "--debug" {
            release = false;
        }
    }

    let mut cmd = Command::new("cargo");
    cmd.arg("build").arg("--target").arg("wasm32-wasip2");
    if release {
        cmd.arg("--release");
    }

    println!("Building guest component for target wasm32-wasip2...");
    let status = match cmd.status() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to execute cargo build: {e}");
            return ExitCode::from(1);
        }
    };

    if !status.success() {
        eprintln!("Build failed with code: {status}");
        return ExitCode::from(1);
    }

    // Locate output wasm
    let pkg_name = get_package_name_from_cargo_toml();
    let profile = if release { "release" } else { "debug" };
    let wasm_name = format!("{}.wasm", pkg_name.replace('-', "_"));
    // Cargo writes under `CARGO_TARGET_DIR` when it is set, so the artifact lookup has to follow it.
    let target_dir = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from);
    let wasm_path = target_dir
        .join("wasm32-wasip2")
        .join(profile)
        .join(&wasm_name);

    if !wasm_path.exists() {
        eprintln!(
            "Compiled artifact not found at expected path: {}",
            wasm_path.display()
        );
        return ExitCode::from(1);
    }

    let server_dir = PathBuf::from("server");
    let _ = fs::create_dir_all(&server_dir);
    let dest_path = server_dir.join("backend.wasm");

    if let Err(e) = fs::copy(&wasm_path, &dest_path) {
        eprintln!("Failed to copy wasm to '{}': {e}", dest_path.display());
        return ExitCode::from(1);
    }

    let meta = fs::metadata(&dest_path).ok();
    let size = meta.map(|m| m.len()).unwrap_or(0);

    println!(
        "Successfully built and copied '{}' ({} bytes)",
        dest_path.display(),
        size
    );

    ExitCode::SUCCESS
}

fn get_package_name_from_cargo_toml() -> String {
    if let Ok(content) = fs::read_to_string("Cargo.toml") {
        for line in content.lines() {
            let trimmed = line.trim();
            if let Some((k, name)) = trimmed.split_once('=') {
                let is_name = k.trim() == "name";
                if is_name {
                    let cleaned = name.trim().trim_matches('"').trim_matches('\'');
                    return cleaned.to_string();
                }
            }
        }
    }
    "demo".to_string()
}

// ==========================================
// TEST
// ==========================================
fn handle_test(args: &[String]) -> ExitCode {
    let mut cmd = Command::new("cargo");
    cmd.arg("test");
    for arg in args {
        cmd.arg(arg);
    }

    let status = match cmd.status() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to execute cargo test: {e}");
            return ExitCode::from(1);
        }
    };

    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

// ==========================================
// PACK
// ==========================================
fn handle_pack(args: &[String]) -> ExitCode {
    let manifest_path = Path::new("manifest.json");
    if !manifest_path.exists() {
        eprintln!("Error: manifest.json not found in current directory. Not a DLabsOS package.");
        return ExitCode::from(1);
    }

    let manifest_str = match fs::read_to_string(manifest_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Failed to read manifest.json: {e}");
            return ExitCode::from(1);
        }
    };

    let manifest_json: serde_json::Value = match serde_json::from_str(&manifest_str) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("manifest.json is invalid JSON: {e}");
            return ExitCode::from(1);
        }
    };

    let slug = match manifest_json.get("slug").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s,
        _ => {
            eprintln!("Error: manifest.json missing required 'slug' field.");
            return ExitCode::from(1);
        }
    };

    let version = match manifest_json.get("version").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s,
        _ => {
            eprintln!("Error: manifest.json missing required 'version' field.");
            return ExitCode::from(1);
        }
    };

    let backend_wasm = Path::new("server").join("backend.wasm");
    if !backend_wasm.exists() {
        println!("server/backend.wasm not found. Running 'cargo dlabs build' first...");
        let code = handle_build(&[]);
        if code != ExitCode::SUCCESS {
            return code;
        }
    }

    let mut out_dir = PathBuf::from(".");
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--out" && i + 1 < args.len() {
            out_dir = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            i += 1;
        }
    }

    let out_file_name = format!("{slug}-{version}.dlpkg");
    let out_path = out_dir.join(&out_file_name);

    let file = match File::create(&out_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "Failed to create archive file '{}': {e}",
                out_path.display()
            );
            return ExitCode::from(1);
        }
    };

    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let mut files_count = 0;

    // Required files
    if let Err(e) = add_file_to_zip(
        &mut zip,
        Path::new("manifest.json"),
        "manifest.json",
        options,
        &mut files_count,
    ) {
        eprintln!("Error packing manifest.json: {e}");
        return ExitCode::from(1);
    }
    if Path::new("README.md").exists() {
        let res = add_file_to_zip(
            &mut zip,
            Path::new("README.md"),
            "README.md",
            options,
            &mut files_count,
        );
        if let Err(e) = res {
            eprintln!("Error packing README.md: {e}");
            return ExitCode::from(1);
        }
    }
    if backend_wasm.exists() {
        let res = add_file_to_zip(
            &mut zip,
            &backend_wasm,
            "server/backend.wasm",
            options,
            &mut files_count,
        );
        if let Err(e) = res {
            eprintln!("Error packing server/backend.wasm: {e}");
            return ExitCode::from(1);
        }
    }

    // Optional directories
    let dirs_to_pack = [
        Path::new("server").join("migrations"),
        PathBuf::from("frontend"),
        PathBuf::from("lang"),
        PathBuf::from("docs"),
        PathBuf::from("sidecar"),
    ];

    for d in &dirs_to_pack {
        if let Err(e) = add_dir_to_zip(&mut zip, d, options, &mut files_count) {
            eprintln!("Error packing directory '{}': {e}", d.display());
            return ExitCode::from(1);
        }
    }

    if let Err(e) = zip.finish() {
        eprintln!("Failed to finalize zip archive: {e}");
        return ExitCode::from(1);
    }

    // Compute SHA256 of resulting archive
    let mut hasher = Sha256::new();
    let mut file = match File::open(&out_path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Failed to reopen archive for verification: {e}");
            return ExitCode::from(1);
        }
    };
    let mut buf = [0u8; 8192];
    let mut total_bytes = 0usize;
    loop {
        let n = match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                eprintln!("Failed reading archive: {e}");
                return ExitCode::from(1);
            }
        };
        hasher.update(&buf[..n]);
        total_bytes += n;
    }
    let sha256_hash = hex::encode(hasher.finalize());

    println!("Successfully packed '{}':", out_path.display());
    println!("  Artifact format: dlabsos-package-v2");
    println!("  Total files:     {files_count}");
    println!("  Size:            {total_bytes} bytes");
    println!("  SHA-256:         {sha256_hash}");

    ExitCode::SUCCESS
}

fn add_file_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    rel_path: &Path,
    zip_entry_name: &str,
    options: SimpleFileOptions,
    files_count: &mut usize,
) -> Result<(), String> {
    if !rel_path.exists() {
        return Ok(());
    }
    let data = fs::read(rel_path).map_err(|e| format!("Read {}: {e}", rel_path.display()))?;
    zip.start_file(zip_entry_name, options)
        .map_err(|e| format!("Zip start file {zip_entry_name}: {e}"))?;
    zip.write_all(&data)
        .map_err(|e| format!("Zip write {zip_entry_name}: {e}"))?;
    *files_count += 1;
    Ok(())
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    dir_path: &Path,
    options: SimpleFileOptions,
    files_count: &mut usize,
) -> Result<(), String> {
    if !dir_path.exists() || !dir_path.is_dir() {
        return Ok(());
    }
    let mut stack = vec![dir_path.to_path_buf()];
    while let Some(current_dir) = stack.pop() {
        let entries = fs::read_dir(&current_dir)
            .map_err(|e| format!("Read dir {}: {e}", current_dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.is_file() {
                let rel = path.strip_prefix(".").unwrap_or(&path);
                let zip_entry = rel.to_string_lossy().replace('\\', "/");
                let data =
                    fs::read(&path).map_err(|e| format!("Read file {}: {e}", path.display()))?;
                zip.start_file(&zip_entry, options)
                    .map_err(|e| format!("Zip start {zip_entry}: {e}"))?;
                zip.write_all(&data)
                    .map_err(|e| format!("Zip write {zip_entry}: {e}"))?;
                *files_count += 1;
            }
        }
    }
    Ok(())
}
