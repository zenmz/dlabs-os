pub mod bindings;
pub mod bus;
pub mod core;
pub mod db;
pub mod files;
pub mod http_client;
pub mod i18n;
pub mod keyvault;
pub mod kv;
pub mod licensing;
pub mod log;
pub mod notify;
pub mod p2p;
pub mod packages;
pub mod process;
pub mod realtime;
pub mod secrets;
pub mod settings;

use wasmtime::component::Linker;

use crate::capabilities::bindings::dlabsos::plugin::{
    bus as wit_bus, core as wit_core, db as wit_db, files as wit_files,
    http_client as wit_http_client, i18n as wit_i18n, keyvault as wit_keyvault, kv as wit_kv,
    licensing as wit_licensing,
    log as wit_log,
    notify as wit_notify,
    p2p as wit_p2p, packages as wit_packages, process as wit_process,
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
        let default_locale = settings::settings_get(&self.services.settings, "locale")
            .await
            .map(|raw| raw.trim_matches('"').to_string())
            .filter(|locale| !locale.is_empty())
            .unwrap_or_else(|| "en".to_string());
        i18n::i18n_translate(
            &self.services.i18n,
            &default_locale,
            &key,
            params_json.as_deref(),
            locale.as_deref(),
        )
    }
}

impl wit_files::Host for PluginCtx {
    async fn read(&mut self, scope: String, path: String) -> Result<Vec<u8>, String> {
        self.permissions.check_files(&scope, false)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_read(&root, &path).await
    }

    async fn write(&mut self, scope: String, path: String, content: Vec<u8>) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_write(&root, &path, &content).await
    }

    async fn delete(&mut self, scope: String, path: String) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_delete(&root, &path).await
    }

    async fn list(&mut self, scope: String, path: String) -> Result<Vec<String>, String> {
        self.permissions.check_files(&scope, false)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_list(&root, &path).await
    }

    async fn list_typed(&mut self, scope: String, path: String) -> Result<Vec<(String, String)>, String> {
        self.permissions.check_files(&scope, false)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_list_typed(&root, &path).await
    }

    async fn create_dir(&mut self, scope: String, path: String) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_create_dir(&root, &path).await
    }

    async fn rename(&mut self, scope: String, source: String, target: String) -> Result<(), String> {
        self.permissions.check_files(&scope, true)?;
        let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), scope.clone()).await?;
        files::files_rename(&root, &source, &target).await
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
            let mut resolved = None;
            for permission in &self.permissions.files {
                self.permissions.check_files(&permission.scope, false)?;
                let root = PluginCtx::scope_root(self.slug.clone(), self.services.clone(), self.db_pool.clone(), permission.scope.clone()).await?;
                if let Ok(path) = process::resolve_scope_cwd(&root, &permission.scope, &dir) {
                    resolved = Some(path);
                    break;
                }
            }
            Some(resolved.ok_or_else(|| format!("permission-denied: process:cwd:{dir}"))?)
        } else {
            None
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

impl wit_notify::Host for PluginCtx {
    async fn send(&mut self, payload_json: String) -> Result<String, String> {
        let sink = self.services.notify_sink().await?;
        sink.send(&self.slug, &payload_json).await
    }

    async fn stop_ringtone(&mut self) -> Result<(), String> {
        let sink = self.services.notify_sink().await?;
        sink.stop_ringtone().await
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
        if let Err(e) = self.permissions.check_p2p() {
            return e;
        }
        p2p::p2p_identity(self.services.p2p.as_ref())
    }

    async fn doc_put(&mut self, topic: String, key: String, value: String) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_put(self.services.p2p.as_ref(), &topic, &key, &value).await
    }

    async fn doc_set_key(
        &mut self,
        topic: String,
        peer: Option<String>,
        key_hex: Option<String>,
    ) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_set_key(self.services.p2p.as_ref(), &topic, peer.as_deref(), key_hex.as_deref()).await
    }

    async fn doc_join(&mut self, topic: String, peers: Vec<String>) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_join(self.services.p2p.as_ref(), &self.doc_topics, &self.slug, &topic, &peers).await
    }

    async fn doc_delete(&mut self, topic: String, key: String) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_delete(self.services.p2p.as_ref(), &topic, &key).await
    }

    async fn doc_put_many(&mut self, topic: String, entries: Vec<(String, String)>) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_put_many(self.services.p2p.as_ref(), &topic, entries).await
    }

    async fn doc_entries(&mut self, topic: String) -> Result<Vec<(String, String)>, String> {
        self.permissions.check_p2p()?;
        p2p::p2p_doc_entries(self.services.p2p.as_ref(), &topic).await
    }

    async fn blob_has(&mut self, hash: String) -> bool {
        self.permissions.check_p2p().is_ok() && p2p::p2p_blob_has(self.services.p2p.as_ref(), &hash)
    }

    async fn blob_pull(&mut self, peer: String, hash: String) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_blob_pull(self.services.p2p.as_ref(), &peer, &hash).await
    }

    async fn contacts(&mut self) -> String {
        if self.permissions.check_p2p().is_err() {
            return "[]".to_string();
        }
        p2p::p2p_contacts(self.services.p2p.as_ref()).await
    }

    async fn mailbox_send_frame(
        &mut self,
        recipient: String,
        app: String,
        msg_type: String,
        id: String,
        payload_json: String,
    ) -> Result<(), String> {
        self.permissions.check_mailbox_app(&self.slug, &app)?;
        p2p::p2p_mailbox_send_frame(self.services.p2p.as_ref(), &recipient, &app, &msg_type, &id, &payload_json).await
    }

    async fn blob_send(&mut self, peer: String, bytes: Vec<u8>, mime: String) -> Result<String, String> {
        self.permissions.check_p2p()?;
        p2p::p2p_blob_send(self.services.p2p.as_ref(), &peer, bytes, &mime).await
    }

    async fn blob_put(&mut self, bytes: Vec<u8>, mime: String) -> Result<String, String> {
        self.permissions.check_p2p()?;
        p2p::p2p_blob_put_local(self.services.p2p.as_ref(), &mime, &bytes)
    }

    async fn blob_mime(&mut self, hash: String) -> Option<String> {
        if self.permissions.check_p2p().is_err() {
            return None;
        }
        p2p::p2p_blob_mime(self.services.p2p.as_ref(), &hash)
    }

    async fn lan_neighbors(&mut self) -> String {
        if self.permissions.check_p2p().is_err() {
            return "[]".to_string();
        }
        p2p::p2p_lan_neighbors(self.services.p2p.as_ref()).await
    }

    async fn online_peers(&mut self) -> String {
        if self.permissions.check_p2p().is_err() {
            return "[]".to_string();
        }
        p2p::p2p_online_peers(self.services.p2p.as_ref()).await
    }

    async fn contact_upsert(&mut self, endpoint: String, trusted: bool) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_contact_upsert(self.services.p2p.as_ref(), &endpoint, trusted).await
    }

    async fn feed_subscribe(&mut self, feed_id: String, members: Vec<String>) -> Result<(), String> {
        // A package may subscribe feeds only for mailboxes it declared, never for another package's.
        if self.permissions.feeds.is_empty() {
            return Err("permission-denied: p2p.feeds".to_string());
        }
        p2p::p2p_feed_subscribe(self.services.p2p.as_ref(), &feed_id, &members).await
    }

    async fn feed_append(&mut self, app: String, feed_id: String, payload: Vec<u8>) -> Result<String, String> {
        // A package appends only to an app it declared; publishing under another package's name is refused.
        if !self.permissions.receives_feed(&app) {
            return Err(format!("permission-denied: p2p.feeds:{app}"));
        }
        p2p::p2p_feed_append(self.services.p2p.as_ref(), &app, &feed_id, &payload).await
    }

    async fn blob_pin(&mut self, hash: String, pinned: bool) -> Result<(), String> {
        self.permissions.check_p2p()?;
        p2p::p2p_blob_pin(self.services.p2p.as_ref(), &hash, pinned)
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
        self.services.license_status(&package_slug).await
    }

    async fn verify_signature(
        &mut self,
        data: Vec<u8>,
        signature: Vec<u8>,
        public_key: String,
    ) -> bool {
        licensing::licensing_verify_signature(&data, &signature, &public_key)
    }

    async fn resolve_cert(&mut self, cert_id: String) -> Result<Option<String>, String> {
        self.permissions.check_license_store()?;
        let store = self.services.license_store().await?;
        Ok(store.resolve_cert(&cert_id).await?.map(|cert| cert.to_string()))
    }

    async fn revoked_cert_ids(&mut self) -> Result<Vec<String>, String> {
        self.permissions.check_license_store()?;
        self.services.license_store().await?.revoked_cert_ids().await
    }

    async fn root_policy(&mut self, epoch: u32) -> Result<Option<String>, String> {
        self.permissions.check_license_store()?;
        let store = self.services.license_store().await?;
        Ok(store.root_policy(epoch).await?.map(|policy| policy.to_string()))
    }

    async fn overview(&mut self) -> Result<String, String> {
        self.permissions.check_license_store()?;
        Ok(self.services.license_store().await?.overview().await?.to_string())
    }

    async fn import_bundle(&mut self, bundle_json: String, held_payloads_json: String) -> Result<String, String> {
        self.permissions.check_license_store()?;
        let bundle = serde_json::from_str(&bundle_json).map_err(|e| format!("invalid bundle JSON: {e}"))?;
        let held = serde_json::from_str(&held_payloads_json).map_err(|e| format!("invalid payloads JSON: {e}"))?;
        let store = self.services.license_store().await?;
        Ok(store.import_bundle(bundle, held).await?.to_string())
    }

    async fn issue_issuer_event(&mut self, event_json: String) -> Result<String, String> {
        self.permissions.check_license_store()?;
        let event: serde_json::Value =
            serde_json::from_str(&event_json).map_err(|e| format!("invalid IssuerEvent JSON: {e}"))?;
        let store = self.services.license_store().await?;
        Ok(store.issue_issuer_event(event).await?.to_string())
    }
}

impl wit_keyvault::Host for PluginCtx {
    async fn unlock(&mut self, role: String, passphrase: String) -> Result<Option<wit_keyvault::UnlockedKey>, String> {
        self.permissions.check_keyvault(&role)?;
        let storage = self.services.keyvault_storage.clone().ok_or("keyvault-unavailable")?;
        keyvault::keyvault_unlock(&storage, &role, &passphrase).await
    }

    async fn exists(&mut self, role: String) -> bool {
        if self.permissions.check_keyvault(&role).is_err() {
            return false;
        }
        self.services.keyvault_storage.as_deref().is_some_and(|storage| keyvault::keyvault_exists(storage, &role))
    }

    async fn generate(&mut self, role: String, passphrase: String) -> Result<(), String> {
        self.permissions.check_keyvault(&role)?;
        let storage = self.services.keyvault_storage.clone().ok_or("keyvault-unavailable")?;
        keyvault::keyvault_generate(&storage, &role, &passphrase).await
    }
}

impl wit_core::Host for PluginCtx {
    async fn get_projects(&mut self) -> Vec<wit_core::ProjectInfo> {
        if self.permissions.check_core().is_err() {
            return Vec::new();
        }
        match self.services.core_provider().await {
            Some(provider) => provider.get_projects().await,
            None => Vec::new(),
        }
    }

    async fn get_task(&mut self, task_id: String) -> Option<wit_core::TaskInfo> {
        if self.permissions.check_core().is_err() {
            return None;
        }
        self.services.core_provider().await?.get_task(&task_id).await
    }

    async fn update_task(&mut self, task_id: String, status: String) -> Result<(), String> {
        self.permissions.check_core()?;
        let provider = self.services.core_provider().await.ok_or_else(|| "core-unavailable".to_string())?;
        provider.update_task(&task_id, &status).await
    }

    async fn machine_id(&mut self) -> Result<(String, String), String> {
        self.permissions.check_core()?;
        let provider = self.services.core_provider().await.ok_or_else(|| "core-unavailable".to_string())?;
        provider.machine_id().await
    }

    async fn agent_base_url(&mut self) -> String {
        self.services
            .agent_base_url
            .clone()
            .unwrap_or_else(|| String::new())
    }

    async fn ai_enabled(&mut self) -> bool {
        let provider = self.services.core_provider.read().await.clone();
        match provider {
            Some(provider) => provider.ai_enabled(),
            None => false,
        }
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

    async fn list_installed(&mut self) -> Result<String, String> {
        self.permissions.check_manage_packages()?;
        Ok(self.services.package_admin().await?.list_installed().await?.to_string())
    }

    async fn pack(&mut self, kind: String, slug: String) -> Result<Vec<u8>, String> {
        self.permissions.check_manage_packages()?;
        self.services.package_admin().await?.pack(&kind, &slug).await
    }

    async fn install(&mut self, kind: String, archive: Vec<u8>) -> Result<String, String> {
        self.permissions.check_manage_packages()?;
        Ok(self.services.package_admin().await?.install(&kind, &archive).await?.to_string())
    }

    async fn node_capabilities(&mut self) -> Result<String, String> {
        self.permissions.check_manage_packages()?;
        Ok(self.services.package_admin().await?.node_capabilities().await.to_string())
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

    wit_notify::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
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
    wit_keyvault::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_core::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(linker, |ctx| {
        ctx
    })?;
    wit_packages::add_to_linker::<PluginCtx, wasmtime::component::HasSelf<PluginCtx>>(
        linker,
        |ctx| ctx,
    )?;

    Ok(())
}
