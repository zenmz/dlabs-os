pub mod bindings;
pub mod db;
pub mod files;
pub mod i18n;
pub mod kv;
pub mod log;
pub mod secrets;
pub mod settings;
pub mod stubs;

use wasmtime::component::Linker;

use crate::capabilities::bindings::dlabsos::plugin::{
    bus, core, db as wit_db, files as wit_files, http_client, i18n as wit_i18n, kv as wit_kv,
    licensing, log as wit_log, p2p, packages, process, realtime, secrets as wit_secrets,
    settings as wit_settings,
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

    // Batch 2 & 3 stubs
    process::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    http_client::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    p2p::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| ctx)?;
    realtime::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    bus::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| ctx)?;
    licensing::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;
    core::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| ctx)?;
    packages::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;

    Ok(())
}
