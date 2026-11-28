//! DLabsOS desktop application shell (Tauri 2).

#![allow(clippy::print_stdout)]

mod shell;

use dlabs_config::{Config, Profile};
use dlabs_db::{migrate, DbPool};
use dlabs_http::{AppState, create_app, initialize_plugin_host, run_server};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, WindowEvent};
use tokio::net::TcpListener;
use tokio::sync::Mutex;

static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

struct DesktopAppState {
    #[allow(dead_code)]
    config: Config,
    shutdown_tx: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut profile_opt: Option<Profile> = None;
    let mut config_path_opt: Option<PathBuf> = None;
    let mut no_sidecars = false;
    let mut print_config = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--no-sidecars" => {
                no_sidecars = true;
            }
            "--print-config" => {
                print_config = true;
            }
            "--help" | "-h" => {
                println!("DLabsOS Desktop Application");
                println!();
                println!("Usage: dlabs-os [OPTIONS]");
                println!();
                println!("Options:");
                println!("  --profile <dev|production>   Set runtime profile");
                println!("  --config <path>              Path to custom config.toml");
                println!(
                    "  --no-sidecars                Run desktop shell without starting supervised sidecars"
                );
                println!("  --print-config               Print resolved configuration and exit");
                println!("  --help, -h                   Show this help message");
                return ExitCode::SUCCESS;
            }
            "--profile" => {
                if i + 1 < args.len() {
                    i += 1;
                    match Profile::from_str(&args[i]) {
                        Ok(p) => profile_opt = Some(p),
                        Err(e) => {
                            eprintln!("Error parsing --profile: {e}");
                            return ExitCode::from(1);
                        }
                    }
                }
            }
            arg if arg.starts_with("--profile=") => {
                let val = &arg["--profile=".len()..];
                match Profile::from_str(val) {
                    Ok(p) => profile_opt = Some(p),
                    Err(e) => {
                        eprintln!("Error parsing --profile: {e}");
                        return ExitCode::from(1);
                    }
                }
            }
            "--config" => {
                if i + 1 < args.len() {
                    i += 1;
                    config_path_opt = Some(PathBuf::from(&args[i]));
                }
            }
            arg if arg.starts_with("--config=") => {
                let val = &arg["--config=".len()..];
                config_path_opt = Some(PathBuf::from(val));
            }
            "--autostart" => {
                // Handled by autostart plugin
            }
            _ => {}
        }
        i += 1;
    }

    let mut config = match Config::load(profile_opt, config_path_opt.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::from(1);
        }
    };
    let context = tauri::generate_context!();
    // A packaged app ships its UI and built-in packages as resources; dev builds keep discovering the checkout.
    let bundled = !tauri::is_dev()
        && tauri::utils::platform::resource_dir(context.package_info(), &tauri::Env::default())
            .is_ok_and(|dir| config.adopt_bundle_root(&dir.join("resources").join("bundle")));
    if !bundled {
        config.adopt_package_workspace_root();
    }

    if print_config {
        println!("DLabsOS Configuration:");
        println!("  Profile:       {}", config.profile);
        println!("  Data Dir:      {}", config.data_dir.display());
        println!("  Core Port:     {}", config.ports.core);
        println!("  Legacy Port:   {}", config.ports.legacy);
        println!("  Workspace:     {}", config.workspace_root.display());
        println!("  Installs:      {}", config.package_roots().installed.display());
        return ExitCode::SUCCESS;
    }
    if let Err(e) = config.ensure_secrets() {
        eprintln!("Failed to provision node secrets: {e}");
        return ExitCode::from(1);
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(&config.log_level)
        .try_init();

    // Finder and Terminal start apps with a 256-descriptor soft limit; the P2P node and package hosts exhaust it.
    if let Err(e) = dlabs_supervisor::raise_file_limit() {
        eprintln!("Desktop: could not raise the open-file limit: {e}");
    }

    let app_state = Arc::new(DesktopAppState {
        config: config.clone(),
        shutdown_tx: Mutex::new(None),
    });

    let app_state_clone = Arc::clone(&app_state);

    let app = match tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_denylist(&["splash"])
                // Launch always goes fullscreen/maximized (`reveal_main_window`); only the windowed frame is remembered.
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        .difference(tauri_plugin_window_state::StateFlags::FULLSCREEN | tauri_plugin_window_state::StateFlags::MAXIMIZED),
                )
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("dlabs-shell")
                .js_init_script(shell::init_script(std::env::consts::OS))
                .build(),
        )
        .invoke_handler(tauri::generate_handler![shell::client_log])
        .on_permission_request({
            let core_port = config.ports.core;
            move |webview, kind| shell::permission_response(&kind, webview.url().ok().as_ref(), core_port)
        })
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // Setup Tray Icon & Menu (single programmatic tray icon; do not also declare app.trayIcon in tauri.conf.json)
            let open_item = MenuItem::with_id(app, "open", "Open DLabsOS", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit DLabsOS", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &quit_item])?;

            let tray_icon =
                match tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")) {
                    Ok(img) => img,
                    Err(_) => match app.default_window_icon() {
                        Some(icon) => icon.clone(),
                        None => {
                            return Err(Box::new(tauri::Error::AssetNotFound(
                                "tray icon not found".into(),
                            )));
                        }
                    },
                };

            let _tray = TrayIconBuilder::new()
                .icon(tray_icon)
                .menu(&menu)
                .tooltip("DLabsOS")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            // Manage App State
            app.manage(Arc::clone(&app_state_clone));

            let handle = app.handle().clone();
            let config_clone = config.clone();
            let state_for_task = Arc::clone(&app_state_clone);

            // Asynchronously launch core services and wait for health
            tauri::async_runtime::spawn(async move {
                // Bind HTTP listener on core port
                let bind_addr = format!("127.0.0.1:{}", config_clone.ports.core);
                let listener = match TcpListener::bind(&bind_addr).await {
                    Ok(l) => l,
                    Err(e) => {
                        // Another DLabsOS core (e.g. dlabs-server) already serves this port: open it instead of failing.
                        let existing = format!("http://127.0.0.1:{}/", config_clone.ports.core);
                        let up = reqwest::get(format!("{existing}_core/up")).await.is_ok_and(|r| r.status().is_success());
                        if up {
                            reveal_main_window(&handle, &existing);
                        } else {
                            reveal_startup_error(&handle, &format!("Port {bind_addr} is in use: {e}"));
                        }
                        return;
                    }
                };

                if let Err(e) = tokio::fs::create_dir_all(&config_clone.data_dir).await {
                    reveal_startup_error(
                        &handle,
                        &format!("Failed to create data directory {}: {e}", config_clone.data_dir.display()),
                    );
                    return;
                }

                let db_path = config_clone.core_db_path();
                let pool = match DbPool::connect(&db_path).await {
                    Ok(pool) => pool,
                    Err(e) => {
                        reveal_startup_error(&handle, &format!("Failed to open core database {}: {e}", db_path.display()));
                        return;
                    }
                };
                if let Err(e) = migrate(&pool).await {
                    reveal_startup_error(&handle, &format!("Failed to migrate core database {}: {e}", db_path.display()));
                    return;
                }
                let event_bus = Arc::new(dlabs_events::EventBus::new(100));
                let p2p_node = match dlabs_core::start_p2p_node(&config_clone).await {
                    Ok(node) => Arc::new(node),
                    Err(e) => {
                        reveal_startup_error(&handle, &format!("Failed to start embedded P2P node: {e}"));
                        return;
                    }
                };
                let p2p_shutdown = Arc::clone(&p2p_node);
                let realtime = match dlabs_http::realtime::start_realtime_service(&config_clone).await {
                    Ok(handle) => Some(handle),
                    Err(e) => {
                        eprintln!("Desktop: realtime server not started (live updates fall back to polling): {e}");
                        None
                    }
                };
                let broadcaster = realtime.as_ref().map(|handle| Arc::clone(&handle.broadcaster));
                let plugin_manager = match initialize_plugin_host(
                    &config_clone,
                    &pool,
                    Arc::clone(&event_bus),
                    Arc::clone(&p2p_node),
                    broadcaster.clone(),
                )
                .await
                {
                    Ok(manager) => manager,
                    Err(e) => {
                        reveal_startup_error(&handle, &format!("Failed to initialize plugin host: {e}"));
                        return;
                    }
                };
                let supervisor = if no_sidecars {
                    None
                } else {
                    match dlabs_core::start_supervisor_service(&config_clone).await {
                        Ok(handle) => Some(handle),
                        Err(e) => {
                            eprintln!("Desktop: package daemon supervisor not started (daemons will not run): {e}");
                            None
                        }
                    }
                };
                let mut http_state = AppState::new()
                    .with_config(Arc::new(config_clone.clone()))
                    .with_db_pool(pool)
                    .with_event_bus(event_bus)
                    .with_p2p_node(p2p_node)
                    .with_plugin_manager(plugin_manager);
                if !no_sidecars {
                    // A supervisor that failed to bind may still be another runner answering on the configured port.
                    http_state = http_state.with_runner(supervisor.as_ref().map_or_else(
                        || dlabs_core::RunnerClient::from_config(&config_clone),
                        dlabs_core::RunnerClient::from_handle,
                    ));
                }
                if let Some(broadcaster) = broadcaster {
                    http_state = http_state.with_broadcaster(broadcaster);
                }
                http_state = http_state.with_desktop_updater(Arc::new(TauriDesktopUpdater { handle: handle.clone() }));
                http_state.load_ai_config().await;
                let http_state = dlabs_http::agent_mesh::start(http_state).await;

                let package_runtime = dlabs_http::plugin_runtime::start_package_runtime(&http_state).await;
                let router = create_app(http_state);
                let metrics = match dlabs_core::start_metrics_service(&config_clone).await {
                    Ok(handle) => Some(handle),
                    Err(e) => {
                        eprintln!("Desktop: metrics service not started: {e}");
                        None
                    }
                };
                let terminal = match dlabs_core::start_pty_service(&config_clone).await {
                    Ok(handle) => Some(handle),
                    Err(e) => {
                        eprintln!("Desktop: terminal service not started: {e}");
                        None
                    }
                };
                let agent = match dlabs_core::start_agent_service(&config_clone, None).await {
                    Ok(handle) => Some(handle),
                    Err(e) => {
                        eprintln!("Desktop: agent runtime not started: {e}");
                        None
                    }
                };
                let (tx, rx) = tokio::sync::oneshot::channel::<()>();
                {
                    let mut guard = state_for_task.shutdown_tx.lock().await;
                    *guard = Some(tx);
                }

                tokio::spawn(async move {
                    let server = run_server(listener, router);
                    tokio::select! {
                        res = server => {
                            if let Err(e) = res {
                                eprintln!("Desktop core server error: {e}");
                            }
                        }
                        _ = rx => {}
                    }
                    if let Some(handle) = supervisor {
                        handle.shutdown().await;
                    }
                    if let Some(handle) = metrics {
                        handle.shutdown().await;
                    }
                    if let Some(handle) = terminal {
                        handle.shutdown().await;
                    }
                    if let Some(handle) = agent {
                        handle.shutdown();
                    }
                    package_runtime.shutdown();
                    if let Some(handle) = realtime {
                        handle.shutdown();
                    }
                    p2p_shutdown.shutdown().await;
                });

                // Poll /_core/up until healthy
                let health_url = format!("http://127.0.0.1:{}/_core/up", config_clone.ports.core);
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(2))
                    .build()
                    .unwrap_or_default();

                let mut healthy = false;
                for _ in 0..60 {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    if let Ok(resp) = client.get(&health_url).send().await
                        && resp.status().is_success()
                    {
                        healthy = true;
                        break;
                    }
                }

                if !healthy {
                    eprintln!("Desktop: core did not become healthy in time");
                }

                reveal_main_window(&handle, &format!("http://127.0.0.1:{}/", config_clone.ports.core));
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .build(context)
    {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Failed to initialize Tauri application: {e}");
            return ExitCode::from(1);
        }
    };

    let exit_state = Arc::clone(&app_state);

    app.run(move |app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event
            && SHUTTING_DOWN
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            api.prevent_exit();
            println!("Desktop: graceful shutdown initiated...");

            let state = Arc::clone(&exit_state);
            let handle = app_handle.clone();

            tauri::async_runtime::block_on(async move {
                // Send HTTP shutdown signal
                if let Some(tx) = state.shutdown_tx.lock().await.take() {
                    let _ = tx.send(());
                }
            });

            println!("Desktop: core shut down cleanly. Exiting app.");
            handle.exit(0);
        }
    });

    ExitCode::SUCCESS
}

/// Shows the main window on `url` and closes the splash.
fn reveal_main_window(handle: &tauri::AppHandle, url: &str) {
    if let Some(main_win) = handle.get_webview_window("main") {
        if let Ok(url) = tauri::Url::parse(url) {
            let _ = main_win.navigate(url);
        }
        let _ = main_win.show();
        // macOS fullscreen is a Space the user leaves with the green button; elsewhere it would hide the taskbar with no way out.
        if cfg!(target_os = "macos") {
            let _ = main_win.set_fullscreen(true);
        } else {
            let _ = main_win.maximize();
        }
        let _ = main_win.set_focus();
    }
    if let Some(splash_win) = handle.get_webview_window("splash") {
        let _ = splash_win.close();
    }
}

/// Replaces the endless splash with a readable error page when the core cannot start.
fn reveal_startup_error(handle: &tauri::AppHandle, detail: &str) {
    use base64::Engine;
    eprintln!("Desktop: {detail}");
    let locale = if std::env::var("LANG").unwrap_or_default().starts_with("id") { "id" } else { "en" };
    let i18n = dlabs_i18n::I18n::default();
    let title = i18n.translate_or_key("desktop.startup_failed", &Default::default(), locale);
    let hint = i18n.translate_or_key("desktop.startup_failed_hint", &Default::default(), locale);
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><body style=\"font-family:system-ui;padding:2rem;color:#222\"><h2>{}</h2><p>{}</p><pre style=\"white-space:pre-wrap;background:#f4f4f4;padding:1rem;border-radius:8px\">{}</pre></body>",
        escape(&title),
        escape(&hint),
        escape(detail)
    );
    let url = format!("data:text/html;charset=utf-8;base64,{}", base64::engine::general_purpose::STANDARD.encode(html));
    reveal_main_window(handle, &url);
}

struct TauriDesktopUpdater {
    handle: tauri::AppHandle,
}

#[async_trait::async_trait]
impl dlabs_http::DesktopUpdater for TauriDesktopUpdater {
    async fn check(&self) -> Result<Option<dlabs_http::DesktopUpdateInfo>, String> {
        use tauri_plugin_updater::UpdaterExt;
        let updater = self.handle.updater().map_err(|e| e.to_string())?;
        let update = updater.check().await.map_err(|e| e.to_string())?;
        Ok(update.map(|u| dlabs_http::DesktopUpdateInfo {
            current_version: u.current_version.clone(),
            target_version: u.version.clone(),
            body: u.body.clone(),
        }))
    }

    async fn apply(&self) -> Result<bool, String> {
        use tauri_plugin_updater::UpdaterExt;
        let updater = self.handle.updater().map_err(|e| e.to_string())?;
        if let Some(update) = updater.check().await.map_err(|e| e.to_string())? {
            update
                .download_and_install(|_, _| {}, || {})
                .await
                .map_err(|e| e.to_string())?;
            return Ok(true);
        }
        Ok(false)
    }

    fn restart(&self) {
        self.handle.restart();
    }
}
