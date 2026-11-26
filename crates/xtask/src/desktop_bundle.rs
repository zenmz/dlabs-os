//! `desktop-bundle`: assembles the read-only tree the Tauri app ships as resources (`apps/desktop/resources/bundle/`).

use std::path::{Path, PathBuf};
use std::process::Command;

/// Package entries a bundled built-in keeps; the same layout a `.dlpkg` unpacks to.
const PACKAGE_ENTRIES: [&str; 7] = ["manifest.json", "README.md", "server/backend.wasm", "server/migrations", "frontend", "lang", "docs"];

const SKIPPED_NAMES: [&str; 3] = [".git", "node_modules", ".DS_Store"];

pub fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let repo = repo_root();
    let out = match args.iter().position(|a| a == "--out") {
        Some(i) => PathBuf::from(args.get(i + 1).ok_or("--out needs a directory")?),
        None => repo.join("apps/desktop/resources/bundle"),
    };
    println!("=== Assembling desktop bundle into {} ===", out.display());
    if out.exists() {
        std::fs::remove_dir_all(&out)?;
    }
    std::fs::create_dir_all(&out)?;

    build_frontend(&repo, &out.join("public/build"))?;
    copy_public_files(&repo.join("public"), &out.join("public"))?;
    copy_tree(&repo.join("resources/themes"), &out.join("resources/themes"))?;

    for kind in ["plugins", "widgets"] {
        for package in builtin_packages(&repo.join(kind))? {
            let name = package.file_name().ok_or("package dir has no name")?;
            let target = out.join(kind).join(name);
            copy_package(&package, &target)?;
            if package.join("Cargo.toml").is_file() {
                let wasm = build_wasm(&repo, &package)?;
                std::fs::create_dir_all(target.join("server"))?;
                std::fs::copy(&wasm, target.join("server/backend.wasm"))?;
            }
            println!("  {kind}/{}", name.to_string_lossy());
        }
    }

    println!("Desktop bundle ready: {}", out.display());
    Ok(())
}

fn repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.ancestors().nth(2).unwrap_or(manifest_dir).to_path_buf()
}

fn run_checked(command: &mut Command) -> Result<(), Box<dyn std::error::Error>> {
    let status = command.status().map_err(|e| format!("failed to start {command:?}: {e}"))?;
    if !status.success() {
        return Err(format!("{command:?} exited with {status}").into());
    }
    Ok(())
}

/// Runs the repo's Vite config through the JS API so the output lands in the bundle without `public/` copied into it.
const VITE_BUILD: &str = "const { build } = await import('vite'); \
    await build({ build: { outDir: process.env.DLABS_BUNDLE_BUILD_DIR, emptyOutDir: true, copyPublicDir: false } });";

fn build_frontend(repo: &Path, out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    println!("  vite build -> {}", out_dir.display());
    run_checked(
        Command::new("node")
            .current_dir(repo)
            .env("DLABS_BUNDLE_BUILD_DIR", out_dir)
            .args(["--input-type=module", "-e", VITE_BUILD]),
    )
}

/// Top-level files of `public/` (favicon, robots); `build/` is rebuilt, `hot` is per machine and dotfiles are web-server config.
fn copy_public_files(public: &Path, out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(out)?;
    for entry in std::fs::read_dir(public)? {
        let entry = entry?;
        let name = entry.file_name();
        if entry.file_type()?.is_file() && name != "hot" && !name.to_string_lossy().starts_with('.') {
            std::fs::copy(entry.path(), out.join(name))?;
        }
    }
    Ok(())
}

/// Package folders whose manifest says `"protected": true`, sorted.
fn builtin_packages(kind_dir: &Path) -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut packages = Vec::new();
    for entry in std::fs::read_dir(kind_dir)? {
        let dir = entry?.path();
        let Ok(raw) = std::fs::read_to_string(dir.join("manifest.json")) else {
            continue;
        };
        let manifest: serde_json::Value = serde_json::from_str(&raw)?;
        if manifest.get("protected").and_then(serde_json::Value::as_bool) == Some(true) {
            packages.push(dir);
        }
    }
    packages.sort();
    Ok(packages)
}

fn copy_package(package: &Path, target: &Path) -> Result<(), Box<dyn std::error::Error>> {
    for entry in PACKAGE_ENTRIES {
        let source = package.join(entry);
        let dest = target.join(entry);
        if source.is_dir() {
            copy_tree(&source, &dest)?;
        } else if source.is_file() {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &dest)?;
        }
    }
    Ok(())
}

fn copy_tree(source: &Path, dest: &Path) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        if SKIPPED_NAMES.iter().any(|skip| entry.file_name() == *skip) {
            continue;
        }
        let target = dest.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Builds the package's WASM backend for `wasm32-wasip2` and returns the artifact path.
fn build_wasm(repo: &Path, package: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let manifest = package.join("Cargo.toml");
    let crate_name = std::fs::read_to_string(&manifest)?
        .lines()
        .find_map(|line| {
            let value = line.trim().strip_prefix("name")?.trim_start().strip_prefix('=')?;
            Some(value.trim().trim_matches('"').replace('-', "_"))
        })
        .ok_or_else(|| format!("no package name in {}", manifest.display()))?;
    let target_dir = repo.join("target/wasm-plugins");
    run_checked(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()))
            .env("CARGO_TARGET_DIR", &target_dir)
            .args(["build", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(&manifest),
    )?;
    Ok(target_dir.join("wasm32-wasip2/release").join(format!("{crate_name}.wasm")))
}
