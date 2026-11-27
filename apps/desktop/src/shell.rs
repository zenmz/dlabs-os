//! Desktop shell behaviour for the webview: the app grants its own camera, microphone and notifications like a native
//! app, and leaves the decision to the operating system's privacy settings instead of browser-style prompts.

use tauri::Url;
use tauri::webview::{PermissionKind, PermissionResponse};

/// Only the core this app started is the app; any other page keeps the webview's default handling.
pub fn is_app_origin(url: &Url, core_port: u16) -> bool {
    url.scheme() == "http"
        && matches!(url.host_str(), Some("127.0.0.1" | "localhost"))
        && url.port_or_known_default() == Some(core_port)
}

/// Webview warnings and errors in the app log: a desktop app has no console anyone can open.
#[tauri::command]
pub fn client_log(level: String, message: String) {
    let message: String = message.chars().take(8000).collect();
    if level == "error" {
        tracing::error!(target: "webview", "{message}");
    } else {
        tracing::warn!(target: "webview", "{message}");
    }
}

pub fn permission_response(kind: &PermissionKind, url: Option<&Url>, core_port: u16) -> PermissionResponse {
    let granted_kind = matches!(
        kind,
        PermissionKind::Camera | PermissionKind::Microphone | PermissionKind::Notifications | PermissionKind::ClipboardRead
    );
    if granted_kind && url.is_some_and(|url| is_app_origin(url, core_port)) {
        PermissionResponse::Allow
    } else {
        PermissionResponse::Default
    }
}

/// Runs before page scripts on every load of the app's webview.
///
/// `__DLABS_DESKTOP__` tells the UI it runs in the desktop shell (copy points at the OS settings, not a browser), and
/// `Notification` is routed to native notifications: WKWebView has no Web Notification API, and WebView2/WebKitGTK
/// would otherwise show a browser permission prompt.
pub fn init_script(os: &str) -> String {
    format!(
        r#"(() => {{
  if (window.__DLABS_DESKTOP__) return;
  const ipc = window.__TAURI_INTERNALS__;
  const hasIpc = !!ipc && typeof ipc.invoke === 'function';
  const privacyPanes = {{
    macos: {{
      camera: 'x-apple.systempreferences:com.apple.preference.security?Privacy_Camera',
      microphone: 'x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone',
    }},
    windows: {{ camera: 'ms-settings:privacy-webcam', microphone: 'ms-settings:privacy-microphone' }},
  }}[{os:?}] || null;
  window.__DLABS_DESKTOP__ = Object.freeze({{
    os: {os:?},
    canOpenPrivacySettings: hasIpc && !!privacyPanes,
    openPrivacySettings: (pane) => {{
      const url = privacyPanes && privacyPanes[pane];
      if (!hasIpc || !url) return Promise.resolve(false);
      return ipc.invoke('plugin:opener|open_url', {{ url }}).then(() => true, () => false);
    }},
  }});
  if (!hasIpc) return;
  let forwarding = false;
  const describe = (value) => {{
    if (typeof value === 'string') return value;
    if (value instanceof Error) return `${{value.name}}: ${{value.message}}`;
    try {{ return JSON.stringify(value); }} catch (_) {{ return String(value); }}
  }};
  const forward = (level, args) => {{
    if (forwarding) return;
    forwarding = true;
    try {{
      ipc.invoke('client_log', {{ level, message: args.map(describe).join(' ') }}).catch(() => {{}});
    }} catch (_) {{}} finally {{ forwarding = false; }}
  }};
  for (const level of ['warn', 'error']) {{
    const original = console[level].bind(console);
    console[level] = (...args) => {{ original(...args); forward(level, args); }};
  }}
  window.addEventListener('error', (e) => forward('error', [e.message, `${{e.filename}}:${{e.lineno}}`]));
  window.addEventListener('unhandledrejection', (e) => forward('error', ['Unhandled rejection', e.reason]));
  class DesktopNotification extends EventTarget {{
    static permission = 'granted';
    static async requestPermission() {{
      try {{
        const state = await ipc.invoke('plugin:notification|request_permission');
        DesktopNotification.permission = state === 'granted' ? 'granted' : 'denied';
      }} catch (_) {{}}
      return DesktopNotification.permission;
    }}
    constructor(title, options = {{}}) {{
      super();
      this.title = String(title ?? '');
      this.body = options.body == null ? '' : String(options.body);
      this.tag = options.tag ?? '';
      this.onclick = null;
      this.onclose = null;
      this.onerror = null;
      this.onshow = null;
      ipc.invoke('plugin:notification|notify', {{ options: {{ title: this.title, body: this.body }} }})
        .then(() => {{ if (typeof this.onshow === 'function') this.onshow(new Event('show')); }})
        .catch((error) => {{ if (typeof this.onerror === 'function') this.onerror(error); }});
    }}
    close() {{}}
  }}
  window.Notification = DesktopNotification;
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn only_the_apps_own_core_is_the_app() {
        assert!(is_app_origin(&url("http://127.0.0.1:5758/"), 5758));
        assert!(is_app_origin(&url("http://localhost:5758/api"), 5758));
        assert!(!is_app_origin(&url("http://127.0.0.1:9999/"), 5758), "another local server is not the app");
        assert!(!is_app_origin(&url("https://example.com:5758/"), 5758));
        assert!(!is_app_origin(&url("http://192.168.1.2:5758/"), 5758));
    }

    #[test]
    fn camera_microphone_and_notifications_are_granted_to_the_app_only() {
        let app = url("http://127.0.0.1:15758/");
        for kind in [PermissionKind::Camera, PermissionKind::Microphone, PermissionKind::Notifications] {
            assert!(matches!(permission_response(&kind, Some(&app), 15758), PermissionResponse::Allow));
            assert!(matches!(permission_response(&kind, Some(&url("https://example.com/")), 15758), PermissionResponse::Default));
            assert!(matches!(permission_response(&kind, None, 15758), PermissionResponse::Default));
        }
        assert!(matches!(permission_response(&PermissionKind::Geolocation, Some(&app), 15758), PermissionResponse::Default));
    }
}
