pub mod bindings;
pub mod bus;
pub mod core;
pub mod db;
pub mod files;
pub mod http_client;
pub mod i18n;
pub mod kv;
pub mod licensing;
pub mod log;
pub mod p2p;
pub mod packages;
pub mod process;
pub mod realtime;
pub mod secrets;
pub mod settings;

use std::path::PathBuf;
use wasmtime::component::Linker;

use crate::capabilities::bindings::dlabsos::plugin::{
    bus as wit_bus, core as wit_core, db as wit_db, files as wit_files,
    http_client as wit_http_client, i18n as wit_i18n, kv as wit_kv, licensing as wit_licensing,
    log as wit_log, p2p as wit_p2p, packages as wit_packages, process as wit_process,
    realtime as wit_realtime, secrets as wit_secrets, settings as wit_settings,
};
use crate::state::PluginCtx;

impl wit_db::Host for PluginCtx {
    async fn query(
        &mut self,
        sql: String,
        params: Vec<String>,
    ) -> Result<Vec<wit_db::QueryRow>, String> {
        self.permissions.check_db()?;
        let pool = self
            .db_pool
            .as_ref()
            .ok_or_else(|| "Database not configured for package".to_string())?;
        db::query_sqlite(pool, &sql, &params).await
    }

    async fn execute(&mut self, sql: String, params: Vec<String>) -> Result<u64, String> {
        self.permissions.check_db()?;
        let pool = self
            .db_pool
            .as_ref()
            .ok_or_else(|| "Database not configured for package".to_string())?;
        db::execute_sqlite(pool, &sql, &params).await
    }

    async fn batch(&mut self, statements: Vec<String>) -> Result<(), String> {
        self.permissions.check_db()?;
        let pool = self
            .db_pool
            .as_ref()
            .ok_or_else(|| "Database not configured for package".to_string())?;
        db::batch_sqlite(pool, &statements).await
    }
}

impl wit_kv::Host for PluginCtx {
    async fn get(&mut self, key: String) -> Option<String> {
        if self.permissions.check_kv().is_err() {
            return None;
        }
        let pool = self.db_pool.as_ref()?;
        kv::kv_get(pool, &key).await
    }

    async fn set(
        &mut self,
        key: String,
        value: String,
        ttl_seconds: Option<u64>,
    ) -> Result<(), String> {
        self.permissions.check_kv()?;
        let pool = self
            .db_pool
            .as_ref()
            .ok_or_else(|| "Database not configured for package".to_string())?;
        kv::kv_set(pool, &key, &value, ttl_seconds).await
    }

    async fn delete(&mut self, key: String) -> Result<(), String> {
        self.permissions.check_kv()?;
        let pool = self
            .db_pool
            .as_ref()
            .ok_or_else(|| "Database not configured for package".to_string())?;
        kv::kv_delete(pool, &key).await
    }
}

impl wit_settings::Host for PluginCtx {
    async fn get(&mut self, key: String) -> Option<String> {
        if self.permissions.check_settings(&key).is_err() {
            return None;
        }
        settings::settings_get(&self.services.settings, &key).await
    }
}

impl wit_log::Host for PluginCtx {
    async fn log(&mut self, level: wit_log::Level, message: String) {
        if self.permissions.check_log().is_ok() {
            log::plugin_log(&self.slug, level, &message);
        }
    }
}

impl wit_i18n::Host for PluginCtx {
    async fn translate(
        &mut self,
        key: String,
        params_json: Option<String>,
        locale: Option<String>,
    ) -> String {
        if self.permissions.check_i18n().is_err() {
            return key;
        }
        i18n::i18n_translate(
            &self.services.i18n,
            "en",
            &key,
            params_json.as_deref(),
            locale.as_deref(),
        )
    }
}

impl wit_files::Host for PluginCtx {
    async fn read(&mut self, scope: String, path: String) -> Result<Vec<u8>, String> {
        self.permissions.check_files(&scope, false)?;
        let root = self.resolve_scope_root(&scope)?;
        files::files_read(&root, &path).await
    }

    async fn write(&mut self, scope: String, path: String, content: Vec<u8>) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = self.resolve_scope_root(&scope)?;
        files::files_write(&root, &path, &content).await
    }

    async fn delete(&mut self, scope: String, path: String) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = self.resolve_scope_root(&scope)?;
        files::files_delete(&root, &path).await
    }

    async fn list(&mut self, scope: String, path: String) -> Result<Vec<String>, String> {
        self.permissions.check_files(&scope, false)?;
        let root = self.resolve_scope_root(&scope)?;
        files::files_list(&root, &path).await
    }
}

impl wit_secrets::Host for PluginCtx {
    async fn encrypt(&mut self, plain: String) -> Result<String, String> {
        self.permissions.check_secrets_encrypt()?;
        let encrypter = self
            .services
            .encrypter
            .as_ref()
            .ok_or_else(|| "secrets encrypter not configured on host".to_string())?;
        secrets::secrets_encrypt(encrypter, &plain)
    }

    async fn decrypt(&mut self, encrypted: String) -> Result<String, String> {
        self.permissions.check_secrets_decrypt()?;
        let encrypter = self
            .services
            .encrypter
            .as_ref()
            .ok_or_else(|| "secrets encrypter not configured on host".to_string())?;
        secrets::secrets_decrypt(encrypter, &encrypted)
    }
}

impl wit_process::Host for PluginCtx {
    async fn run(
        &mut self,
        program: String,
        args: Vec<String>,
        cwd: Option<String>,
    ) -> Result<wit_process::ProcessOutput, String> {
        self.permissions.check_process(&program, &args)?;

        let cwd_path = if let Some(dir) = cwd {
            Some(
                self.resolve_scope_root(&dir)
                    .unwrap_or_else(|_| PathBuf::from(&dir)),
            )
        } else {
            self.resolve_scope_root("data").ok()
        };

        process::process_run(
            &program,
            &args,
            cwd_path.as_deref(),
            std::time::Duration::from_secs(60),
        )
        .await
    }
}

impl wit_http_client::Host for PluginCtx {
    async fn send(
        &mut self,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
    ) -> Result<wit_http_client::HttpResponse, String> {
        let parsed_url = url::Url::parse(&url).map_err(|e| format!("Invalid URL '{url}': {e}"))?;
        let host = parsed_url.host_str().unwrap_or_default();
        let port = parsed_url.port_or_known_default().unwrap_or(80);
        self.permissions.check_http(host, port)?;

        http_client::http_send(
            &self.services.http_client,
            &method,
            &url,
            &headers,
            body.as_deref(),
            std::time::Duration::from_secs(30),
        )
        .await
    }
}

impl wit_realtime::Host for PluginCtx {
    async fn publish(
        &mut self,
        channel: String,
        event: String,
        payload_json: String,
    ) -> Result<(), String> {
        self.permissions.check_realtime(&self.slug, &channel)?;
        if let Some(broadcaster) = &self.services.broadcaster {
            realtime::realtime_publish(broadcaster, &channel, &event, &payload_json).await
        } else {
            Ok(())
        }
    }
}

impl wit_bus::Host for PluginCtx {
    async fn publish(&mut self, event: String, payload_json: String) -> Result<(), String> {
        self.permissions.check_bus()?;
        bus::bus_publish(&self.services.event_bus, &self.slug, &event, &payload_json).await
    }

    async fn enqueue(
        &mut self,
        job: String,
        payload_json: String,
        delay_seconds: Option<u64>,
    ) -> Result<String, String> {
        self.permissions.check_bus()?;
        bus::bus_enqueue(
            self.services.job_queue.as_deref(),
            &self.slug,
            &job,
            &payload_json,
            delay_seconds,
        )
        .await
    }
}

impl wit_p2p::Host for PluginCtx {
    async fn mailbox_send(
        &mut self,
        recipient: String,
        kind: String,
        payload: Vec<u8>,
    ) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_mailbox_send(
            self.services.p2p.as_ref(),
            &self.slug,
            &recipient,
            &kind,
            &payload,
        )
        .await
    }

    async fn doc_get(&mut self, doc_id: String) -> Option<Vec<u8>> {
        if self.permissions.check_p2p().is_err() {
            return None;
        }
        p2p::p2p_doc_get(self.services.p2p.as_ref(), &doc_id).await
    }

    async fn blob_get(&mut self, hash: String) -> Option<Vec<u8>> {
        if self.permissions.check_p2p().is_err() {
            return None;
        }
        p2p::p2p_blob_get(self.services.p2p.as_ref(), &hash).await
    }

    async fn identity(&mut self) -> String {
        if self.permissions.check_p2p().is_err() {
            return String::new();
        }
        p2p::p2p_identity(self.services.p2p.as_ref())
    }
}

impl wit_licensing::Host for PluginCtx {
    async fn get_status(&mut self, package_slug: String) -> wit_licensing::LicenseStatus {
        if self
            .permissions
            .check_licensing(&self.slug, &package_slug)
            .is_err()
        {
            return wit_licensing::LicenseStatus {
                valid: false,
                tier: "none".to_string(),
                expires_at: None,
            };
        }
        licensing::licensing_get_status(&self.services.licensing_tier, true, None)
    }

    async fn verify_signature(
        &mut self,
        data: Vec<u8>,
        signature: Vec<u8>,
        public_key: String,
    ) -> bool {
        licensing::licensing_verify_signature(&data, &signature, &public_key)
    }
}

impl wit_core::Host for PluginCtx {
    async fn get_projects(&mut self) -> Vec<wit_core::ProjectInfo> {
        if self.permissions.check_core().is_err() {
            return Vec::new();
        }
        let store = self.services.core_store.read().await;
        store.get_projects()
    }

    async fn get_task(&mut self, task_id: String) -> Option<wit_core::TaskInfo> {
        if self.permissions.check_core().is_err() {
            return None;
        }
        let store = self.services.core_store.read().await;
        store.get_task(&task_id)
    }

    async fn update_task(&mut self, task_id: String, status: String) -> Result<(), String> {
        self.permissions.check_core()?;
        let mut store = self.services.core_store.write().await;
        store.update_task(&task_id, &status)
    }
}

impl wit_packages::Host for PluginCtx {
    async fn call(
        &mut self,
        target_package: String,
        point: String,
        method: String,
        input_json: String,
    ) -> Result<String, String> {
        self.permissions.check_packages(&target_package)?;
        self.services
            .call_package(&target_package, &point, &method, &input_json)
            .await
    }
}

/// Register all DLabsOS capability interfaces into the component Linker.
pub fn add_capabilities_to_linker(linker: &mut Linker<PluginCtx>) -> wasmtime::Result<()> {
    // Batch 1 capabilities
    wit_db::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| ctx)?;
    wit_kv::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| ctx)?;
    wit_settings::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_log::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_i18n::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_files::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_secrets::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;

    // Batch 2 capabilities
    wit_process::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_http_client::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_realtime::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_bus::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;

    // Batch 3 capabilities
    wit_p2p::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_licensing::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    wit_core::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_packages::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;

    Ok(())
}
