use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

use crate::capabilities::bindings::dlabsos::plugin::process::ProcessOutput;

/// Platform-independent service control command specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformCommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

/// Resolve hosts file path for a specific platform (`macos`, `linux`, `windows`).
pub fn hosts_path_for_platform(os: &str) -> PathBuf {
    if os == "windows" {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    } else {
        PathBuf::from("/etc/hosts")
    }
}

/// Validate service action against the allowlist.
pub fn validate_service_action(service: &str, action: &str) -> Result<(), String> {
    if service.is_empty()
        || !service
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '-'))
    {
        return Err(format!("Invalid service identifier: '{service}'"));
    }

    let allowed_actions = ["start", "stop", "restart", "reload", "status"];
    if !allowed_actions.contains(&action) {
        return Err(format!(
            "Invalid service action '{action}'. Allowed: {allowed_actions:?}"
        ));
    }

    Ok(())
}

/// Build OS-specific command specification for controlling a system service.
pub fn service_command_for_platform(
    os: &str,
    service: &str,
    action: &str,
) -> Result<PlatformCommandSpec, String> {
    validate_service_action(service, action)?;

    match os {
        "macos" => Ok(PlatformCommandSpec {
            program: "brew".to_string(),
            args: vec![
                "services".to_string(),
                action.to_string(),
                service.to_string(),
            ],
        }),
        "linux" => Ok(PlatformCommandSpec {
            program: "systemctl".to_string(),
            args: vec![action.to_string(), service.to_string()],
        }),
        "windows" => {
            let win_action = match action {
                "start" => "start",
                "stop" => "stop",
                "status" => "query",
                other => other,
            };
            let program = if win_action == "query" { "sc.exe" } else { "net" };
            Ok(PlatformCommandSpec {
                program: program.to_string(),
                args: vec![win_action.to_string(), service.to_string()],
            })
        }
        other => Err(format!("Unsupported platform '{other}'")),
    }
}

/// Build OS-specific commands for applying global user environment variables.
pub fn env_global_commands_for_platform(
    os: &str,
    vars: &HashMap<String, String>,
) -> Result<Vec<PlatformCommandSpec>, String> {
    let mut keys: Vec<&String> = vars.keys().collect();
    keys.sort();

    for key in &keys {
        if key.is_empty()
            || key.chars().next().is_some_and(|c| c.is_ascii_digit())
            || !key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(format!("Invalid global environment variable name: '{key}'"));
        }
        if let Some(val) = vars.get(*key)
            && (val.contains('\n') || val.contains('\r'))
        {
            return Err(format!("Environment variable '{key}' value cannot contain newlines"));
        }
    }

    match os {
        "macos" => Ok(keys
            .into_iter()
            .map(|k| PlatformCommandSpec {
                program: "launchctl".to_string(),
                args: vec!["setenv".to_string(), k.clone(), vars[k].clone()],
            })
            .collect()),
        "linux" => Ok(keys
            .into_iter()
            .map(|k| PlatformCommandSpec {
                program: "systemctl".to_string(),
                args: vec![
                    "--user".to_string(),
                    "set-environment".to_string(),
                    format!("{k}={}", vars[k]),
                ],
            })
            .collect()),
        "windows" => Ok(keys
            .into_iter()
            .map(|k| PlatformCommandSpec {
                program: "setx".to_string(),
                args: vec![k.clone(), vars[k].clone()],
            })
            .collect()),
        other => Err(format!("Unsupported platform '{other}'")),
    }
}

/// Get system hosts file path, respecting DLABS_HOSTS_PATH environment variable for testing.
pub fn hosts_path() -> PathBuf {
    #[cfg(test)]
    if let Ok(p) = std::env::var("DLABS_HOSTS_PATH")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }

    hosts_path_for_platform(std::env::consts::OS)
}

/// Validate IP address (IPv4 or IPv6).
pub fn is_valid_ip(ip: &str) -> bool {
    ip.parse::<IpAddr>().is_ok()
}

/// Validate domain name according to hostname rules.
pub fn is_valid_domain(domain: &str) -> bool {
    if domain.is_empty() || domain.len() > 253 {
        return false;
    }
    if domain.contains(' ') || domain.contains('\t') || domain.contains('\n') || domain.contains('\r') {
        return false;
    }
    // Disallow invalid characters
    for part in domain.split('.') {
        if part.is_empty() || part.len() > 63 {
            return false;
        }
        if part.starts_with('-') || part.ends_with('-') {
            return false;
        }
        for c in part.chars() {
            if !c.is_ascii_alphanumeric() && c != '-' && c != '_' {
                return false;
            }
        }
    }
    true
}

/// Parse hosts file contents into list of (ip, domain).
pub fn parse_hosts(content: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 {
            let ip = parts[0];
            let domain = parts[1];
            if is_valid_ip(ip) && is_valid_domain(domain) {
                entries.push((ip.to_string(), domain.to_string()));
            }
        }
    }

    entries
}

/// Add entry to hosts file.
pub fn add_hosts_entry(path: &Path, ip: &str, domain: &str) -> Result<(), String> {
    if !is_valid_ip(ip) {
        return Err(format!("Invalid IP address: '{ip}'"));
    }
    if !is_valid_domain(domain) {
        return Err(format!("Invalid domain: '{domain}'"));
    }

    let existing = if path.exists() {
        std::fs::read_to_string(path).map_err(|e| format!("Failed to read hosts file: {e}"))?
    } else {
        String::new()
    };

    let entries = parse_hosts(&existing);
    if entries.iter().any(|(i, d)| i == ip && d == domain) {
        // Already present
        return Ok(());
    }

    let mut new_content = existing;
    if !new_content.is_empty() && !new_content.ends_with('\n') {
        new_content.push('\n');
    }
    new_content.push_str(&format!("{ip}\t{domain}\n"));

    std::fs::write(path, new_content).map_err(|e| format!("Failed to write hosts file: {e}"))?;
    Ok(())
}

/// Remove entry from hosts file.
pub fn remove_hosts_entry(path: &Path, domain: &str) -> Result<(), String> {
    if !is_valid_domain(domain) {
        return Err(format!("Invalid domain: '{domain}'"));
    }

    if !path.exists() {
        return Ok(());
    }

    let existing =
        std::fs::read_to_string(path).map_err(|e| format!("Failed to read hosts file: {e}"))?;

    let mut lines = Vec::new();
    for line in existing.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('#') {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 2 && parts[1] == domain {
                continue;
            }
        }
        lines.push(line);
    }

    let mut new_content = lines.join("\n");
    if !new_content.is_empty() {
        new_content.push('\n');
    }

    std::fs::write(path, new_content).map_err(|e| format!("Failed to write hosts file: {e}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Dispatch and execute an elevated verb with optional custom hosts path (for testing).
pub async fn run_elevated_verb_with_hosts(
    args: &[String],
    custom_hosts: Option<&Path>,
) -> Result<ProcessOutput, String> {
    if args.is_empty() {
        return Err("No elevated verb provided".to_string());
    }

    let verb = args[0].as_str();

    match verb {
        "hosts_list" => {
            let path = custom_hosts.map(PathBuf::from).unwrap_or_else(hosts_path);
            let content = if path.exists() {
                std::fs::read_to_string(&path)
                    .map_err(|e| format!("Failed to read hosts file: {e}"))?
            } else {
                String::new()
            };

            let entries = parse_hosts(&content);
            let json_items: Vec<serde_json::Value> = entries
                .into_iter()
                .map(|(ip, domain)| {
                    serde_json::json!({
                        "ip": ip,
                        "domain": domain
                    })
                })
                .collect();

            let stdout = serde_json::to_string(&json_items)
                .map_err(|e| format!("JSON serialization error: {e}"))?;

            Ok(ProcessOutput {
                exit_code: 0,
                stdout,
                stderr: String::new(),
            })
        }

        "hosts_add" => {
            if args.len() < 3 {
                return Err("Usage: elevated hosts_add <ip> <domain>".to_string());
            }
            let ip = &args[1];
            let domain = &args[2];
            let path = custom_hosts.map(PathBuf::from).unwrap_or_else(hosts_path);

            add_hosts_entry(&path, ip, domain)?;

            Ok(ProcessOutput {
                exit_code: 0,
                stdout: format!("Added {domain} ({ip}) to hosts\n"),
                stderr: String::new(),
            })
        }

        "hosts_remove" => {
            if args.len() < 2 {
                return Err("Usage: elevated hosts_remove <domain>".to_string());
            }
            let domain = &args[1];
            let path = custom_hosts.map(PathBuf::from).unwrap_or_else(hosts_path);

            remove_hosts_entry(&path, domain)?;

            Ok(ProcessOutput {
                exit_code: 0,
                stdout: format!("Removed {domain} from hosts\n"),
                stderr: String::new(),
            })
        }

        "service" => {
            if args.len() < 3 {
                return Err("Usage: elevated service <service_name> <action>".to_string());
            }
            let service = args[1].as_str();
            let action = args[2].as_str();

            let spec = service_command_for_platform(std::env::consts::OS, service, action)?;

            #[cfg(test)]
            if std::env::var("DLABS_MOCK_SERVICES").ok().as_deref() == Some("1") {
                return Ok(ProcessOutput {
                    exit_code: 0,
                    stdout: format!("Mock service {service} {action} succeeded\n"),
                    stderr: String::new(),
                });
            }

            let mut cmd = Command::new(&spec.program);
            cmd.args(&spec.args);
            cmd.stdout(Stdio::piped());
            cmd.stderr(Stdio::piped());

            match cmd.output().await {
                Ok(out) => Ok(ProcessOutput {
                    exit_code: out.status.code().unwrap_or(0),
                    stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&out.stderr).to_string(),
                }),
                Err(e) => Err(format!("Failed to execute {}: {e}", spec.program)),
            }
        }

        "nginx_reload" => {
            #[cfg(test)]
            if std::env::var("DLABS_MOCK_SERVICES").ok().as_deref() == Some("1") {
                return Ok(ProcessOutput {
                    exit_code: 0,
                    stdout: "Mock nginx test and reload successful\n".to_string(),
                    stderr: String::new(),
                });
            }

            // Step 1: nginx -t
            let mut test_cmd = Command::new("nginx");
            test_cmd.arg("-t");
            test_cmd.stdout(Stdio::piped());
            test_cmd.stderr(Stdio::piped());

            let test_out = match test_cmd.output().await {
                Ok(out) => out,
                Err(e) => return Err(format!("Failed to execute nginx -t: {e}")),
            };

            if !test_out.status.success() {
                return Ok(ProcessOutput {
                    exit_code: test_out.status.code().unwrap_or(1),
                    stdout: String::from_utf8_lossy(&test_out.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&test_out.stderr).to_string(),
                });
            }

            // Step 2: nginx -s reload
            let mut reload_cmd = Command::new("nginx");
            reload_cmd.args(["-s", "reload"]);
            reload_cmd.stdout(Stdio::piped());
            reload_cmd.stderr(Stdio::piped());

            match reload_cmd.output().await {
                Ok(out) => Ok(ProcessOutput {
                    exit_code: out.status.code().unwrap_or(0),
                    stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&out.stderr).to_string(),
                }),
                Err(e) => Err(format!("Failed to execute nginx -s reload: {e}")),
            }
        }

        "env_global_apply" => {
            if args.len() < 2 {
                return Err("Usage: elevated env_global_apply <json_vars>".to_string());
            }

            let json_str = &args[1];
            let vars: HashMap<String, String> = serde_json::from_str(json_str)
                .map_err(|e| format!("Invalid JSON payload for env_global_apply: {e}"))?;

            let specs = env_global_commands_for_platform(std::env::consts::OS, &vars)?;
            let mut stdout_log = String::new();
            for spec in &specs {
                let mut cmd = Command::new(&spec.program);
                cmd.args(&spec.args);
                let _ = cmd.output().await;
                stdout_log.push_str(&format!("{} {}\n", spec.program, spec.args.join(" ")));
            }

            #[cfg(target_os = "macos")]
            {
                // Write LaunchAgent plist if home directory exists
                if let Some(home) = std::env::var_os("HOME") {
                    let launch_agents = PathBuf::from(home).join("Library/LaunchAgents");
                    let _ = std::fs::create_dir_all(&launch_agents);
                    let plist_path = launch_agents.join("com.dlabs.envglobal.plist");

                    let mut program_args = vec!["/bin/launchctl".to_string()];
                    for (k, v) in &vars {
                        program_args.push("setenv".to_string());
                        program_args.push(k.clone());
                        program_args.push(v.clone());
                    }

                    let args_xml = program_args
                        .iter()
                        .map(|a| format!("        <string>{}</string>", xml_escape(a)))
                        .collect::<Vec<_>>()
                        .join("\n");

                    let plist_content = format!(
                        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.dlabs.envglobal</string>
    <key>ProgramArguments</key>
    <array>
{args_xml}
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
                    );
                    let _ = std::fs::write(plist_path, plist_content);
                }
            }

            Ok(ProcessOutput {
                exit_code: 0,
                stdout: stdout_log,
                stderr: String::new(),
            })
        }

        "mkcert_install" => {
            #[cfg(test)]
            if std::env::var("DLABS_MOCK_SERVICES").ok().as_deref() == Some("1") {
                return Ok(ProcessOutput {
                    exit_code: 0,
                    stdout: "Mock mkcert -install completed successfully\n".to_string(),
                    stderr: String::new(),
                });
            }

            let mut cmd = Command::new("mkcert");
            cmd.arg("-install");
            cmd.stdout(Stdio::piped());
            cmd.stderr(Stdio::piped());

            match cmd.output().await {
                Ok(out) => Ok(ProcessOutput {
                    exit_code: out.status.code().unwrap_or(0),
                    stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&out.stderr).to_string(),
                }),
                Err(e) => Err(format!("Failed to execute mkcert -install: {e}")),
            }
        }

        other => Err(format!("Unknown elevated verb: '{other}'")),
    }
}

/// Dispatch and execute an elevated verb.
pub async fn run_elevated_verb(args: &[String]) -> Result<ProcessOutput, String> {
    run_elevated_verb_with_hosts(args, None).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_and_invalid_ips() {
        assert!(is_valid_ip("127.0.0.1"));
        assert!(is_valid_ip("10.0.0.1"));
        assert!(is_valid_ip("::1"));
        assert!(is_valid_ip("fe80::1"));

        assert!(!is_valid_ip("999.999.999.999"));
        assert!(!is_valid_ip("bukan-ip"));
        assert!(!is_valid_ip("127.0.0.1.extra"));
        assert!(!is_valid_ip(""));
    }

    #[test]
    fn test_valid_and_invalid_domains() {
        assert!(is_valid_domain("demo.test"));
        assert!(is_valid_domain("api.my-app.local"));
        assert!(is_valid_domain("localhost"));

        assert!(!is_valid_domain(""));
        assert!(!is_valid_domain("bad domain with spaces"));
        assert!(!is_valid_domain("-starts-with-dash.test"));
        assert!(!is_valid_domain("ends-with-dash-.test"));
    }

    #[test]
    fn test_parse_hosts() {
        let content = r#"
# Komentar
127.0.0.1   demo.test
   # Indented
::1         localhost
malformed
10.0.0.5    api.demo.test extra
"#;
        let entries = parse_hosts(content);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], ("127.0.0.1".to_string(), "demo.test".to_string()));
        assert_eq!(entries[1], ("::1".to_string(), "localhost".to_string()));
        assert_eq!(entries[2], ("10.0.0.5".to_string(), "api.demo.test".to_string()));
    }

    #[test]
    fn test_add_and_remove_hosts_entry() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let path = tmp.path();

        add_hosts_entry(path, "127.0.0.1", "demo.test").unwrap();
        let entries = parse_hosts(&std::fs::read_to_string(path).unwrap());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], ("127.0.0.1".to_string(), "demo.test".to_string()));

        // Adding duplicate is idempotent
        add_hosts_entry(path, "127.0.0.1", "demo.test").unwrap();
        let entries = parse_hosts(&std::fs::read_to_string(path).unwrap());
        assert_eq!(entries.len(), 1);

        // Remove
        remove_hosts_entry(path, "demo.test").unwrap();
        let entries = parse_hosts(&std::fs::read_to_string(path).unwrap());
        assert_eq!(entries.len(), 0);
    }

    #[tokio::test]
    async fn test_run_elevated_verb_hosts() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let hosts_path = tmp.path();

        let res = run_elevated_verb_with_hosts(
            &["hosts_add".to_string(), "127.0.0.1".to_string(), "mytest.local".to_string()],
            Some(hosts_path),
        )
        .await
        .unwrap();
        assert_eq!(res.exit_code, 0);

        let list_res = run_elevated_verb_with_hosts(
            &["hosts_list".to_string()],
            Some(hosts_path),
        )
        .await
        .unwrap();
        assert_eq!(list_res.exit_code, 0);
        let items: Vec<serde_json::Value> = serde_json::from_str(&list_res.stdout).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["domain"], "mytest.local");

        let rem_res = run_elevated_verb_with_hosts(
            &["hosts_remove".to_string(), "mytest.local".to_string()],
            Some(hosts_path),
        )
        .await
        .unwrap();
        assert_eq!(rem_res.exit_code, 0);

        let list_res2 = run_elevated_verb_with_hosts(
            &["hosts_list".to_string()],
            Some(hosts_path),
        )
        .await
        .unwrap();
        let items2: Vec<serde_json::Value> = serde_json::from_str(&list_res2.stdout).unwrap();
        assert_eq!(items2.len(), 0);
    }

    #[test]
    fn test_cross_platform_hosts_paths() {
        assert_eq!(hosts_path_for_platform("macos"), PathBuf::from("/etc/hosts"));
        assert_eq!(hosts_path_for_platform("linux"), PathBuf::from("/etc/hosts"));
        assert_eq!(
            hosts_path_for_platform("windows"),
            PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
        );
    }

    #[test]
    fn test_cross_platform_service_commands() {
        assert_eq!(
            service_command_for_platform("macos", "nginx", "restart").unwrap(),
            PlatformCommandSpec {
                program: "brew".to_string(),
                args: vec!["services".into(), "restart".into(), "nginx".into()],
            }
        );
        assert_eq!(
            service_command_for_platform("linux", "nginx", "reload").unwrap(),
            PlatformCommandSpec {
                program: "systemctl".to_string(),
                args: vec!["reload".into(), "nginx".into()],
            }
        );
        assert_eq!(
            service_command_for_platform("windows", "nginx", "start").unwrap(),
            PlatformCommandSpec {
                program: "net".to_string(),
                args: vec!["start".into(), "nginx".into()],
            }
        );
        assert_eq!(
            service_command_for_platform("windows", "nginx", "status").unwrap(),
            PlatformCommandSpec {
                program: "sc.exe".to_string(),
                args: vec!["query".into(), "nginx".into()],
            }
        );
        assert!(service_command_for_platform("linux", "nginx", "rm -rf").is_err());
        assert!(service_command_for_platform("macos", "bad;service", "start").is_err());
    }

    #[test]
    fn test_cross_platform_env_global_commands() {
        let mut vars = HashMap::new();
        vars.insert("APP_DEBUG".to_string(), "true".to_string());

        let mac = env_global_commands_for_platform("macos", &vars).unwrap();
        assert_eq!(mac[0].program, "launchctl");
        assert_eq!(mac[0].args, vec!["setenv", "APP_DEBUG", "true"]);

        let lin = env_global_commands_for_platform("linux", &vars).unwrap();
        assert_eq!(lin[0].program, "systemctl");
        assert_eq!(lin[0].args, vec!["--user", "set-environment", "APP_DEBUG=true"]);

        let win = env_global_commands_for_platform("windows", &vars).unwrap();
        assert_eq!(win[0].program, "setx");
        assert_eq!(win[0].args, vec!["APP_DEBUG", "true"]);

        let mut bad = HashMap::new();
        bad.insert("bad-key".to_string(), "1".to_string());
        assert!(env_global_commands_for_platform("macos", &bad).is_err());
    }
}
