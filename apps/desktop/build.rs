fn main() {
    // `client_log` is reachable from the app's own origin through the `app-origin` capability.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&["client_log"])),
    )
    .expect("failed to run tauri-build");
}
