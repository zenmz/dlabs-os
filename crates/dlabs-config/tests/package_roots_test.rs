#![allow(clippy::unwrap_used, clippy::expect_used, unsafe_code)]

use dlabs_config::{Config, PackageRoots};
use std::path::PathBuf;
use std::sync::Mutex;

// Tests mutate process env; serialise them.
static ENV: Mutex<()> = Mutex::new(());

#[test]
fn shared_root_by_default() {
    let config = Config::for_data_dir(PathBuf::from("/data"));
    assert_eq!(config.package_roots(), PackageRoots::single(&config.workspace_root));
}

#[test]
fn shipped_bundle_sends_installs_to_data_dir() {
    let _guard = ENV.lock().unwrap();
    // SAFETY: serialised by ENV; no other thread reads the environment meanwhile.
    unsafe { std::env::remove_var("DLABS_WORKSPACE_ROOT") };
    let data = tempfile::tempdir().unwrap();
    let bundle = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(bundle.path().join("plugins")).unwrap();

    let mut config = Config::for_data_dir(data.path().to_path_buf());
    assert!(config.adopt_bundle_root(bundle.path()));
    let roots = config.package_roots();
    assert_eq!(roots.bundle, bundle.path());
    assert_eq!(roots.installed, data.path().join("workspace"));
    assert!(roots.is_split());
}

#[test]
fn configured_install_root_survives_bundle_adoption() {
    let _guard = ENV.lock().unwrap();
    // SAFETY: serialised by ENV.
    unsafe { std::env::remove_var("DLABS_WORKSPACE_ROOT") };
    let bundle = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(bundle.path().join("plugins")).unwrap();

    let mut config = Config::for_data_dir(PathBuf::from("/data"));
    config.install_root = Some(PathBuf::from("/srv/packages"));
    assert!(config.adopt_bundle_root(bundle.path()));
    assert_eq!(config.package_roots().installed, PathBuf::from("/srv/packages"));
}

#[test]
fn missing_bundle_or_env_override_keeps_workspace() {
    let _guard = ENV.lock().unwrap();
    let bundle = tempfile::tempdir().unwrap();
    let mut config = Config::for_data_dir(PathBuf::from("/data"));
    // SAFETY: serialised by ENV.
    unsafe { std::env::remove_var("DLABS_WORKSPACE_ROOT") };
    assert!(!config.adopt_bundle_root(bundle.path()), "a bundle without plugins/ is not adopted");

    std::fs::create_dir_all(bundle.path().join("plugins")).unwrap();
    // SAFETY: serialised by ENV.
    unsafe { std::env::set_var("DLABS_WORKSPACE_ROOT", "/repo") };
    assert!(!config.adopt_bundle_root(bundle.path()), "DLABS_WORKSPACE_ROOT wins over the shipped bundle");
    // SAFETY: serialised by ENV.
    unsafe { std::env::remove_var("DLABS_WORKSPACE_ROOT") };
    assert_eq!(config.workspace_root, PathBuf::from("/data"));
    assert_eq!(config.install_root, None);
}

#[test]
fn install_root_layers_from_file_and_env() {
    let _guard = ENV.lock().unwrap();
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("config.toml");
    std::fs::write(&file, "workspace_root = \"/repo\"\ninstall_root = \"/from-file\"\n").unwrap();
    // SAFETY: serialised by ENV.
    unsafe {
        std::env::remove_var("DLABS_WORKSPACE_ROOT");
        std::env::set_var("DLABS_DATA_DIR", data.path());
    }
    let from_file = Config::load(None, Some(&file)).unwrap();
    assert_eq!(from_file.install_root, Some(PathBuf::from("/from-file")));

    // SAFETY: serialised by ENV.
    unsafe { std::env::set_var("DLABS_INSTALL_ROOT", "/from-env") };
    let from_env = Config::load(None, Some(&file)).unwrap();
    // SAFETY: serialised by ENV.
    unsafe {
        std::env::remove_var("DLABS_INSTALL_ROOT");
        std::env::remove_var("DLABS_DATA_DIR");
    }
    assert_eq!(from_env.package_roots().installed, PathBuf::from("/from-env"));
    assert_eq!(from_env.package_roots().bundle, PathBuf::from("/repo"));
}
