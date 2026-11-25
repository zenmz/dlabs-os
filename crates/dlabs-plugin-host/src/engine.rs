use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tracing::info;
use wasmtime::{
    Config, Engine, InstanceAllocationStrategy, PoolingAllocationConfig, WasmBacktraceDetails,
};

use crate::error::PluginHostError;

/// Host engine manager configuring Wasmtime with pooling allocator and background epoch ticker.
pub struct HostEngine {
    engine: Engine,
    running: Arc<AtomicBool>,
    _ticker_thread: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for HostEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostEngine").finish_non_exhaustive()
    }
}

impl HostEngine {
    /// Initialize a new host engine with pooling allocator and 100ms epoch ticker thread.
    pub fn new() -> Result<Self, PluginHostError> {
        let mut config = Config::new();
        config.wasm_component_model(true);
        config.epoch_interruption(true);
        config.wasm_backtrace_details(WasmBacktraceDetails::Enable);

        // Configure pooling allocator for high-concurrency instance reuse
        let mut pooling = PoolingAllocationConfig::default();
        pooling.total_component_instances(500);
        pooling.total_core_instances(1000);
        pooling.total_memories(1000);
        pooling.max_memory_size(1024 * 1024 * 1024); // Up to 1 GB max limit per linear memory
        pooling.table_elements(100_000);
        config.allocation_strategy(InstanceAllocationStrategy::Pooling(pooling));

        let engine = Engine::new(&config).map_err(|e| {
            PluginHostError::Engine(format!("Failed to initialize Wasmtime engine: {e}"))
        })?;

        // Spawn dedicated OS thread for epoch ticking (never blocked by async worker pool)
        let engine_clone = engine.clone();
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();

        let ticker_thread = std::thread::Builder::new()
            .name("dlabs-wasm-epoch".to_string())
            .spawn(move || {
                while running_clone.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(100));
                    engine_clone.increment_epoch();
                }
            })
            .map_err(|e| {
                PluginHostError::Engine(format!("Failed to spawn epoch ticker thread: {e}"))
            })?;

        info!(
            "Initialized DLabs plugin host engine with pooling allocator and epoch ticker thread"
        );

        Ok(Self {
            engine,
            running,
            _ticker_thread: Some(ticker_thread),
        })
    }

    /// Reference to the underlying Wasmtime engine.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }
}

impl Drop for HostEngine {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}
