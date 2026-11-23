//! DLabsOS desktop application shell (Tauri 2).

#![allow(clippy::print_stdout)]

use dlabs_config::{Config, Profile};
use dlabs_core::LegacyStack;
use dlabs_http::{AppState, create_app, run_server};
use dlabs_legacy::{LegacyForwarder, OwnershipMap};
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
    legacy_stack: Mutex<Option<LegacyStack>>,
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
                println!("Usage: dlabs-desktop [OPTIONS]");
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

    let config = match Config::load(profile_opt, config_path_opt.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to load configuration: {e}");
            return ExitCode::from(1);
        }
    };

    if print_config {
        println!("DLabsOS Configuration:");
        println!("  Profile:       {}", config.profile);
        println!("  Data Dir:      {}", config.data_dir.display());
        println!("  Core Port:     {}", config.ports.core);
        println!("  Legacy Port:   {}", config.ports.legacy);
        return ExitCode::SUCCESS;
    }

    let _ = tracing_subscriber::fmt()
        .with_env_filter(&config.log_level)
        .try_init();

    let app_state = Arc::new(DesktopAppState {
        config: config.clone(),
        legacy_stack: Mutex::new(None),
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
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // Setup Tray Icon & Menu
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
                if !no_sidecars {
                    let legacy_path = config_clone.resolve_legacy_path();
                    let sidecar_logs = config_clone.data_dir.join("logs").join("sidecars");
                    let mut stack = LegacyStack::new(legacy_path, config_clone.ports, sidecar_logs);
                    println!("Desktop: starting supervised legacy sidecar stack...");
                    if let Err(e) = stack.start().await {
                        eprintln!("Desktop: failed to start legacy sidecars: {e}");
                    } else {
                        let mut guard = state_for_task.legacy_stack.lock().await;
                        *guard = Some(stack);
                    }
                }

                // Bind HTTP listener on core port
                let bind_addr = format!("127.0.0.1:{}", config_clone.ports.core);
                let listener = match TcpListener::bind(&bind_addr).await {
                    Ok(l) => l,
                    Err(e) => {
                        eprintln!("Desktop: failed to bind core listener on {bind_addr}: {e}");
                        return;
                    }
                };

                let forwarder = Arc::new(LegacyForwarder::new(config_clone.ports.legacy));
                let ownership = Arc::new(OwnershipMap::default_embedded());
                let http_state = AppState {
                    forwarder,
                    ownership,
                    legacy_port: config_clone.ports.legacy,
                    force_legacy: config_clone.legacy.force_legacy.clone(),
                };

                let router = create_app(http_state);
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

                // Navigate main window and reveal
                let app_url = format!("http://127.0.0.1:{}/", config_clone.ports.core);
                if let Some(main_win) = handle.get_webview_window("main") {
                    if let Ok(url) = tauri::Url::parse(&app_url) {
                        let _ = main_win.navigate(url);
                    }
                    let _ = main_win.show();
                    let _ = main_win.set_focus();
                }

                // Close splash screen
                if let Some(splash_win) = handle.get_webview_window("splash") {
                    let _ = splash_win.close();
                }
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
        .build(tauri::generate_context!())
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

                // Stop supervised legacy sidecars
                let mut stack_guard = state.legacy_stack.lock().await;
                if let Some(mut stack) = stack_guard.take() {
                    println!("Desktop: stopping supervised legacy sidecars...");
                    if let Err(e) = stack.stop().await {
                        eprintln!("Desktop: error stopping sidecars: {e}");
                    }
                }
            });

            println!("Desktop: sidecars stopped. Exiting app.");
            handle.exit(0);
        }
    });

    ExitCode::SUCCESS
}
