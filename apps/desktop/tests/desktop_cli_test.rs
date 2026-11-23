use std::error::Error;
use std::process::Command;

#[test]
fn test_desktop_cli_help() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_dlabs-desktop"))
        .arg("--help")
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("DLabsOS Desktop Application"));
    assert!(stdout.contains("--profile"));
    assert!(stdout.contains("--no-sidecars"));
    Ok(())
}

#[test]
fn test_desktop_cli_print_config_dev_profile() -> Result<(), Box<dyn Error>> {
    let output = Command::new(env!("CARGO_BIN_EXE_dlabs-desktop"))
        .args(["--print-config", "--profile", "dev"])
        .output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Profile:       dev"));
    assert!(stdout.contains("Core Port:     15758"));
    assert!(stdout.contains("Legacy Port:   15760"));
    Ok(())
}
