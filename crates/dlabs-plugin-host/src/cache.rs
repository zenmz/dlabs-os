#![allow(unsafe_code)]

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use tracing::{debug, warn};
use wasmtime::Engine;
use wasmtime::component::Component;

use crate::error::PluginHostError;

/// Disk-backed compilation cache for WebAssembly components.
#[derive(Debug, Clone)]
pub struct CompileCache {
    cache_dir: PathBuf,
}

impl CompileCache {
    /// Create a new compile cache at the given root directory.
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        let cache_dir = cache_dir.into();
        let wasm_dir = cache_dir.join("wasm");
        if let Err(e) = fs::create_dir_all(&wasm_dir) {
            warn!(
                "Failed to create wasm compile cache directory at {:?}: {e}",
                wasm_dir
            );
        }
        Self { cache_dir }
    }

    /// Compute the SHA-256 cache key from component bytes and wasmtime version.
    pub fn compute_cache_key(&self, wasm_bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(wasm_bytes);
        // Bind cache key to wasmtime version to avoid deserializing mismatched bytecode
        hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
        hex::encode(hasher.finalize())
    }

    /// Retrieve pre-compiled component from cache or compile and save to cache.
    pub fn get_or_compile(
        &self,
        engine: &Engine,
        slug: &str,
        wasm_bytes: &[u8],
    ) -> Result<Component, PluginHostError> {
        let key = self.compute_cache_key(wasm_bytes);
        let wasm_dir = self.cache_dir.join("wasm");
        let cache_file = wasm_dir.join(format!("{key}.bin"));

        if cache_file.exists() {
            // Safety: The cache file was written by this host process with a matching SHA-256
            // of the source component and package version. If deserialization fails, the file is dropped.
            match unsafe { Component::deserialize_file(engine, &cache_file) } {
                Ok(comp) => {
                    debug!(slug = %slug, cache_key = %key, "Loaded compiled component from disk cache");
                    return Ok(comp);
                }
                Err(err) => {
                    warn!(slug = %slug, cache_key = %key, "Failed to deserialize cached component, recompiling: {err}");
                    let _ = fs::remove_file(&cache_file);
                }
            }
        }

        debug!(slug = %slug, "Compiling WebAssembly component");
        let component = Component::new(engine, wasm_bytes)
            .map_err(|e| PluginHostError::Compile(format!("{slug}: {e}")))?;

        // Try to serialize and write to disk cache
        if let Ok(serialized) = component.serialize() {
            if let Err(e) = self.write_atomic(&wasm_dir, &cache_file, &serialized) {
                warn!(slug = %slug, "Failed to write compiled component to cache: {e}");
            } else {
                debug!(slug = %slug, cache_key = %key, "Saved compiled component to disk cache");
            }
        }

        Ok(component)
    }

    fn write_atomic(&self, dir: &Path, dest: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        use std::io::Write;
        temp.write_all(bytes)?;
        temp.persist(dest).map_err(|e| e.error)?;
        Ok(())
    }
}
