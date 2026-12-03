//! Desktop shell route (`GET /`) and boot payload generator.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_db::DbPool;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

/// Boot state injected inline into `index.html` to avoid UI flash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BootPayload {
    pub onboarded: bool,
    #[serde(rename = "featureTourSeen")]
    pub feature_tour_seen: bool,
    #[serde(rename = "lockEnabled")]
    pub lock_enabled: bool,
    #[serde(rename = "idleMinutes")]
    pub idle_minutes: i64,
    #[serde(rename = "pinLength")]
    pub pin_length: usize,
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub locale: String,
    pub reverb: Option<ReverbBootConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReverbBootConfig {
    pub key: String,
    pub host: String,
    pub port: u16,
    pub scheme: String,
}

/// Resolves boot payload from SQLite database and the node configuration.
pub async fn resolve_boot_payload(
    pool: Option<&DbPool>,
    locale: &str,
    config: &dlabs_config::Config,
) -> BootPayload {
    let mut onboarded = false;
    let mut feature_tour_seen = false;
    let mut lock_enabled = false;
    let mut pin_length = 6;
    let mut idle_minutes = 0;
    let mut display_name = String::new();
    let mut boot_locale = locale.to_string();

    if let Some(pool) = pool {
        let rows = sqlx::query(
            "SELECT key, value FROM settings WHERE key IN (
                'onboarding_completed',
                'feature_tour_seen',
                'lock_pin',
                'lock_idle_minutes',
                'user_display_name',
                'locale'
            )",
        )
        .fetch_all(pool.inner())
        .await
        .unwrap_or_default();

        for row in rows {
            let key: String = row.try_get("key").unwrap_or_default();
            let raw_val: String = row.try_get("value").unwrap_or_default();
            let parsed_json: Option<serde_json::Value> = serde_json::from_str(&raw_val).ok();

            match key.as_str() {
                "onboarding_completed" => {
                    onboarded = parsed_json
                        .and_then(|v| v.as_bool())
                        .unwrap_or(raw_val == "1" || raw_val == "true");
                }
                "feature_tour_seen" => {
                    feature_tour_seen = parsed_json
                        .and_then(|v| v.as_bool())
                        .unwrap_or(raw_val == "1" || raw_val == "true");
                }
                "lock_pin" => {
                    if let Some(val) = parsed_json {
                        lock_enabled = true;
                        if let Some(len) = val.get("length").and_then(serde_json::Value::as_u64) {
                            pin_length = len as usize;
                        }
                    } else if !raw_val.is_empty() {
                        lock_enabled = true;
                    }
                }
                "lock_idle_minutes" => {
                    idle_minutes = parsed_json
                        .and_then(|v| v.as_i64())
                        .or_else(|| raw_val.parse::<i64>().ok())
                        .unwrap_or(0);
                }
                "user_display_name" => {
                    display_name = parsed_json
                        .and_then(|v| v.as_str().map(ToString::to_string))
                        .unwrap_or_else(|| raw_val.to_string());
                }
                "locale" => {
                    let stored = parsed_json
                        .and_then(|v| v.as_str().map(ToString::to_string))
                        .unwrap_or_else(|| raw_val.trim_matches('"').to_string());
                    if matches!(stored.as_str(), "en" | "id") {
                        boot_locale = stored;
                    }
                }
                _ => {}
            }
        }
    }

    let reverb = resolve_reverb_config(config);

    BootPayload {
        onboarded,
        feature_tour_seen,
        lock_enabled,
        idle_minutes,
        pin_length,
        display_name,
        locale: boot_locale,
        reverb,
    }
}

/// Realtime (Pusher protocol) credentials of the in-process server; `REVERB_HOST/PORT/SCHEME` override the address the browser uses.
#[must_use]
pub fn resolve_reverb_config(config: &dlabs_config::Config) -> Option<ReverbBootConfig> {
    if !config.realtime.is_complete() {
        return None;
    }
    let host = std::env::var("REVERB_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port = std::env::var("REVERB_PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(config.ports.realtime);
    let scheme = std::env::var("REVERB_SCHEME").unwrap_or_else(|_| "http".to_string());

    Some(ReverbBootConfig {
        key: config.realtime.app_key.clone(),
        host,
        port,
        scheme,
    })
}

/// Renders an import map script tag for shared modules.
#[must_use]
pub fn render_import_map(
    hot_url: Option<&str>,
    manifest: Option<&HashMap<String, serde_json::Value>>,
    prefix: &str,
) -> String {
    let mut imports = serde_json::Map::new();

    if let Some(hot) = hot_url {
        let hot = hot.trim_end_matches('/');
        imports.insert(
            "svelte".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/svelte.js")),
        );
        imports.insert(
            "svelte/store".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/svelte-store.js")),
        );
        imports.insert(
            "svelte/internal/client".to_string(),
            serde_json::json!(format!(
                "{hot}/resources/js/kernel/shared/svelte-internal-client.js"
            )),
        );
        imports.insert(
            "svelte/internal/disclose-version".to_string(),
            serde_json::json!(format!(
                "{hot}/resources/js/kernel/shared/svelte-internal-disclose-version.js"
            )),
        );
        imports.insert(
            "svelte/internal/flags/legacy".to_string(),
            serde_json::json!(format!(
                "{hot}/resources/js/kernel/shared/svelte-internal-flags-legacy.js"
            )),
        );
        imports.insert(
            "svelte/internal/init-operations".to_string(),
            serde_json::json!(format!(
                "{hot}/resources/js/kernel/shared/svelte-internal-init-operations.js"
            )),
        );
        imports.insert(
            "svelte/animate".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/svelte.js")),
        );
        imports.insert(
            "svelte/transition".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/svelte.js")),
        );
        imports.insert(
            "svelte/easing".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/svelte.js")),
        );
        imports.insert(
            "@dlabsos/ui".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/ui.js")),
        );
        imports.insert(
            "@dlabsos/shared".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/shared.js")),
        );
        imports.insert(
            "@dlabsos/kernel".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/kernel.js")),
        );
        imports.insert(
            "@dlabsos/i18n".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/i18n.js")),
        );
        imports.insert(
            "@dlabsos/sdk".to_string(),
            serde_json::json!(format!("{hot}/resources/js/sdk/index.js")),
        );
        imports.insert(
            "@lucide/svelte".to_string(),
            serde_json::json!(format!("{hot}/resources/js/kernel/shared/lucide.js")),
        );
    } else if let Some(man) = manifest {
        let get_file = |entry: &str| -> Option<String> {
            man.get(entry)
                .and_then(|item| item.get("file"))
                .and_then(serde_json::Value::as_str)
                .map(|f| format!("{prefix}/{f}"))
        };

        let svelte_file = get_file("resources/js/kernel/shared/svelte.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/svelte.js"));
        let store_file = get_file("resources/js/kernel/shared/svelte-store.js")
            .unwrap_or_else(|| svelte_file.clone());
        let svelte_client_file = get_file("resources/js/kernel/shared/svelte-internal-client.js")
            .unwrap_or_else(|| svelte_file.clone());
        let svelte_disclose_file =
            get_file("resources/js/kernel/shared/svelte-internal-disclose-version.js")
                .unwrap_or_else(|| svelte_file.clone());
        let svelte_flags_file =
            get_file("resources/js/kernel/shared/svelte-internal-flags-legacy.js")
                .unwrap_or_else(|| svelte_file.clone());
        let svelte_init_ops_file =
            get_file("resources/js/kernel/shared/svelte-internal-init-operations.js")
                .unwrap_or_else(|| svelte_file.clone());
        let ui_file = get_file("resources/js/kernel/shared/ui.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/ui.js"));
        let shared_file = get_file("resources/js/kernel/shared/shared.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/shared.js"));
        let kernel_file = get_file("resources/js/kernel/shared/kernel.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/kernel.js"));
        let i18n_file = get_file("resources/js/kernel/shared/i18n.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/i18n.js"));
        let lucide_file = get_file("resources/js/kernel/shared/lucide.js")
            .unwrap_or_else(|| format!("{prefix}/assets/shared/lucide.js"));

        imports.insert("svelte".to_string(), serde_json::json!(svelte_file));
        imports.insert("svelte/store".to_string(), serde_json::json!(store_file));
        imports.insert(
            "svelte/internal/client".to_string(),
            serde_json::json!(svelte_client_file),
        );
        imports.insert(
            "svelte/internal/disclose-version".to_string(),
            serde_json::json!(svelte_disclose_file),
        );
        imports.insert(
            "svelte/internal/flags/legacy".to_string(),
            serde_json::json!(svelte_flags_file),
        );
        imports.insert(
            "svelte/internal/init-operations".to_string(),
            serde_json::json!(svelte_init_ops_file),
        );
        imports.insert("svelte/animate".to_string(), serde_json::json!(svelte_file));
        imports.insert(
            "svelte/transition".to_string(),
            serde_json::json!(svelte_file),
        );
        imports.insert("svelte/easing".to_string(), serde_json::json!(svelte_file));
        imports.insert("@dlabsos/ui".to_string(), serde_json::json!(ui_file));
        imports.insert(
            "@dlabsos/shared".to_string(),
            serde_json::json!(shared_file),
        );
        imports.insert(
            "@dlabsos/kernel".to_string(),
            serde_json::json!(kernel_file),
        );
        imports.insert("@dlabsos/i18n".to_string(), serde_json::json!(i18n_file));
        imports.insert("@lucide/svelte".to_string(), serde_json::json!(lucide_file));
        // Only a build that emitted the SDK entry can serve it; a missing mapping beats a 404 import.
        if let Some(sdk_file) = get_file("resources/js/sdk/index.js") {
            imports.insert("@dlabsos/sdk".to_string(), serde_json::json!(sdk_file));
        }
    }

    if imports.is_empty() {
        return String::new();
    }

    let map_obj = serde_json::json!({ "imports": imports });
    let map_json = serde_json::to_string(&map_obj).unwrap_or_default();
    format!(r#"<script type="importmap">{map_json}</script>"#)
}

/// Renders Vite tags from `public/hot` or `public/build/manifest.json`.
#[must_use]
pub fn render_vite_tags(workspace_root: &Path, base_url: &str) -> String {
    let hot_path = workspace_root.join("public/hot");
    if hot_path.is_file()
        && let Ok(hot_content) = std::fs::read_to_string(&hot_path)
    {
        let hot_url = hot_content.trim();
        if !hot_url.is_empty() {
            let import_map = render_import_map(Some(hot_url), None, "");
            return format!(
                r#"{import_map}<script type="module" src="{hot_url}/@vite/client"></script><link rel="stylesheet" href="{hot_url}/resources/css/app.css" /><script type="module" src="{hot_url}/resources/js/kernel/desktop/main.js"></script>"#
            );
        }
    }

    let manifest_path = workspace_root.join("public/build/manifest.json");
    if let Ok(manifest_content) = std::fs::read_to_string(&manifest_path)
        && let Ok(manifest) =
            serde_json::from_str::<HashMap<String, serde_json::Value>>(&manifest_content)
    {
        let entries = [
            "resources/css/app.css",
            "resources/js/kernel/desktop/main.js",
        ];

        let mut css_files = Vec::new();
        let mut js_preloads = Vec::new();
        let mut entry_scripts = Vec::new();
        let mut visited = BTreeSet::new();

        for entry in entries {
            if let Some(item) = manifest.get(entry) {
                collect_manifest_chunks(
                    item,
                    &manifest,
                    &mut css_files,
                    &mut js_preloads,
                    &mut entry_scripts,
                    &mut visited,
                );
            }
        }

        let mut out = String::new();
        let prefix = if base_url.is_empty() {
            "/build".to_string()
        } else {
            format!("{base_url}/build")
        };

        let import_map = render_import_map(None, Some(&manifest), &prefix);
        out.push_str(&import_map);

        for css in &css_files {
            out.push_str(&format!(
                r#"<link rel="preload" as="style" href="{prefix}/{css}" />"#
            ));
        }
        for js in &js_preloads {
            out.push_str(&format!(
                r#"<link rel="modulepreload" as="script" href="{prefix}/{js}" />"#
            ));
        }
        for css in &css_files {
            out.push_str(&format!(
                r#"<link rel="stylesheet" href="{prefix}/{css}" />"#
            ));
        }
        for js in &entry_scripts {
            out.push_str(&format!(
                r#"<script type="module" src="{prefix}/{js}"></script>"#
            ));
        }
        return out;
    }

    String::new()
}

fn collect_manifest_chunks(
    item: &serde_json::Value,
    manifest: &HashMap<String, serde_json::Value>,
    css_files: &mut Vec<String>,
    js_preloads: &mut Vec<String>,
    entry_scripts: &mut Vec<String>,
    visited: &mut BTreeSet<String>,
) {
    if let Some(file) = item.get("file").and_then(serde_json::Value::as_str) {
        if file.ends_with(".css") && !css_files.contains(&file.to_string()) {
            css_files.push(file.to_string());
        } else if file.ends_with(".js") {
            if !js_preloads.contains(&file.to_string()) {
                js_preloads.push(file.to_string());
            }
            if !entry_scripts.contains(&file.to_string()) {
                entry_scripts.push(file.to_string());
            }
        }
    }

    if let Some(css_arr) = item.get("css").and_then(serde_json::Value::as_array) {
        for c in css_arr {
            if let Some(c_str) = c.as_str()
                && !css_files.contains(&c_str.to_string())
            {
                css_files.push(c_str.to_string());
            }
        }
    }

    if let Some(imports) = item.get("imports").and_then(serde_json::Value::as_array) {
        for imp in imports {
            if let Some(imp_key) = imp.as_str()
                && visited.insert(imp_key.to_string())
                && let Some(sub_item) = manifest.get(imp_key)
            {
                collect_manifest_chunks(
                    sub_item,
                    manifest,
                    css_files,
                    js_preloads,
                    entry_scripts,
                    visited,
                );
            }
        }
    }
}

/// Renders the complete HTML shell page identical to `workspace/index.blade.php`.
#[must_use]
pub fn render_shell_html(workspace_root: &Path, boot: &BootPayload, base_url: &str) -> String {
    let vite_tags = render_vite_tags(workspace_root, base_url);
    let boot_json = serde_json::to_string(boot).unwrap_or_else(|_| "{}".to_string());

    format!(
        r#"<!DOCTYPE html>
<html lang="{locale}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>DLabsOS</title>
    
    <link rel="icon" href="/favicon.ico?v=2026071901" sizes="48x48" type="image/x-icon">
    <link rel="apple-touch-icon" href="/favicon.ico?v=2026071901">
    {vite_tags}</head>
<body class="desktop-body">
    
    <script>window.__DLABS_BOOT__ = {boot_json};</script>
    <div id="desktop"></div>
</body>
</html>
"#,
        locale = boot.locale
    )
}

/// Records one gate-readiness snapshot per UTC day on desktop load, ignoring any error so page load never fails.
pub async fn record_gate_snapshot_if_needed(
    pool: Option<&DbPool>,
    license: &dlabs_licensing::LicenseService,
    roots: dlabs_config::PackageRoots<'_>,
) {
    let Some(pool) = pool else { return };
    let surfaces = crate::licensing_routes::installed_surfaces(roots);
    let gate = crate::licensing_routes::gate_readiness(pool, license, surfaces);
    if let Err(e) = gate.snapshot_today().await {
        tracing::debug!("gate snapshot skipped or failed on shell load: {e}");
    }
}

/// Desktop shell route handler (`GET /`).
pub async fn shell_handler(
    State(state): State<crate::AppState>,
    req: Request,
) -> Response {
    let locale = req
        .extensions()
        .get::<crate::locale::ResolvedLocale>()
        .map(|l| l.0.as_str())
        .unwrap_or("en");

    let pool = state.pool().await;
    record_gate_snapshot_if_needed(pool.as_ref(), &state.license_service, state.package_roots()).await;
    let boot = resolve_boot_payload(pool.as_ref(), locale, &state.config).await;

    let host = req
        .headers()
        .get(axum::http::header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let base_url = if host.is_empty() {
        String::new()
    } else {
        format!("http://{host}")
    };

    let html = render_shell_html(&state.workspace_root, &boot, &base_url);
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/html; charset=UTF-8")],
        html,
    )
        .into_response()
}
