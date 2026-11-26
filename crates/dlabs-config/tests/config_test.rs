#![allow(clippy::unwrap_used)]

use dlabs_config::{Config, PortLayout, Profile};

#[test]
fn test_default_production_ports() {
    let ports = PortLayout::for_profile(Profile::Production);
    assert_eq!(ports.core, 5758);
    assert_eq!(ports.legacy, 5760);
    assert_eq!(ports.realtime, 8081);
    assert_eq!(ports.p2p, 3040);
    assert_eq!(ports.metrics, 3030);
    assert_eq!(ports.pty, 3031);
    assert_eq!(ports.runner, 3034);
    assert_eq!(ports.ai_chat, 3037);
    assert_eq!(ports.code_server, 3050);
}

#[test]
fn fresh_install_generates_secrets_once_and_keeps_them() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config::for_data_dir(tmp.path().to_path_buf());
    assert!(config.ensure_secrets().unwrap());
    let key = config.secrets.app_key.clone().unwrap();
    assert!(key.starts_with("base64:"));
    assert!(config.realtime.is_complete());

    let mut reloaded = Config::load(None, Some(&config.config_file_path())).unwrap();
    assert!(!reloaded.ensure_secrets().unwrap());
    assert_eq!(reloaded.secrets.app_key.as_deref(), Some(key.as_str()));
    assert_eq!(reloaded.realtime, config.realtime);
}

#[test]
fn test_dev_profile_ports_offset() {
    let prod = PortLayout::for_profile(Profile::Production);
    let dev = PortLayout::for_profile(Profile::Dev);

    assert_eq!(dev.core, prod.core + 10000);
    assert_eq!(dev.legacy, prod.legacy + 10000);
    assert_eq!(dev.realtime, prod.realtime + 10000);
    assert_eq!(dev.p2p, prod.p2p + 10000);
    assert_eq!(dev.metrics, prod.metrics + 10000);
    assert_eq!(dev.pty, prod.pty + 10000);
    assert_eq!(dev.runner, prod.runner + 10000);
    assert_eq!(dev.ai_chat, prod.ai_chat + 10000);
    assert_eq!(dev.code_server, prod.code_server + 10000);
}

#[test]
fn test_dev_data_dir_isolated() {
    let prod_dir = Config::default_data_dir(Profile::Production).unwrap();
    let dev_dir = Config::default_data_dir(Profile::Dev).unwrap();

    assert_ne!(prod_dir, dev_dir);
    assert_eq!(dev_dir, prod_dir.join("dev"));
}

#[test]
fn test_config_toml_layering() {
    let tmp = tempfile::tempdir().unwrap();
    let config_file = tmp.path().join("config.toml");
    std::fs::write(
        &config_file,
        r#"
log_level = "warn"

[ports]
core = 9999
legacy = 9998
"#,
    )
    .unwrap();

    let cfg = Config::load(Some(Profile::Production), Some(&config_file)).unwrap();
    assert_eq!(cfg.log_level, "warn");
    assert_eq!(cfg.ports.core, 9999);
    assert_eq!(cfg.ports.legacy, 9998);
    assert_eq!(cfg.ports.realtime, 8081);
}

#[test]
fn test_config_force_legacy() {
    let tmp = tempfile::tempdir().unwrap();
    let config_file = tmp.path().join("config.toml");
    std::fs::write(
        &config_file,
        r#"
[legacy]
force_legacy = ["package-dnote", "kernel-window-layout"]
"#,
    )
    .unwrap();

    let cfg = Config::load(Some(Profile::Production), Some(&config_file)).unwrap();
    assert_eq!(
        cfg.legacy.force_legacy,
        vec![
            "package-dnote".to_string(),
            "kernel-window-layout".to_string()
        ]
    );
}
