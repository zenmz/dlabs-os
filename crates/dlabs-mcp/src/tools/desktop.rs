use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};

/// `desktop.get_preferences`
pub struct DesktopGetPreferencesTool;

#[async_trait]
impl Tool for DesktopGetPreferencesTool {
    fn name(&self) -> &str {
        "desktop.get_preferences"
    }

    fn description(&self) -> &str {
        "Saved desktop display preferences: background (photo + photographer credit, null = default gradient) and theme (light/dark/auto). Use when the user asks what the current theme/background is."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let background = ctx.get_setting("desktop_background").unwrap_or(Value::Null);
        let theme = ctx
            .get_setting("desktop_theme")
            .unwrap_or_else(|| Value::String("auto".to_string()));

        Ok(ToolCallResult::json(&json!({
            "background": background,
            "theme": theme
        })))
    }
}

/// `desktop.list_installed_packages`
pub struct DesktopListPackagesTool;

#[async_trait]
impl Tool for DesktopListPackagesTool {
    fn name(&self) -> &str {
        "desktop.list_installed_packages"
    }

    fn description(&self) -> &str {
        "Lists all packages (plugins and widgets) currently installed in DLabsOS with their slugs. Call when the model needs to know which capabilities/packages are available on the desktop."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {}
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let plugins = ctx.plugins.read().map(|g| g.clone()).unwrap_or_default();
        let widgets = ctx.widgets.read().map(|g| g.clone()).unwrap_or_default();
        let total_installed = plugins.len() + widgets.len();

        Ok(ToolCallResult::json(&json!({
            "plugins": plugins,
            "widgets": widgets,
            "total_installed": total_installed
        })))
    }
}

/// `desktop.set_background`
pub struct DesktopSetBackgroundTool;

impl DesktopSetBackgroundTool {
    const IMAGE_HOSTS: [&'static str; 2] = ["images.unsplash.com", "plus.unsplash.com"];

    pub fn allowed_image_url(url: &str) -> bool {
        if url.starts_with('/') && !url.starts_with("//") {
            return true;
        }

        for host in Self::IMAGE_HOSTS {
            let prefix1 = format!("https://{host}/");
            let prefix2 = format!("https://{host}?");
            if url.starts_with(&prefix1) || url.starts_with(&prefix2) || url == format!("https://{host}") {
                return true;
            }
        }

        false
    }
}

#[async_trait]
impl Tool for DesktopSetBackgroundTool {
    fn name(&self) -> &str {
        "desktop.set_background"
    }

    fn description(&self) -> &str {
        "Set the desktop background to a given photo URL, or reset:true to return to the default gradient. Equivalent to choosing \"Change Background…\" in the desktop context menu. The effect shows after the browser tab reloads."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "Full-resolution photo URL. Required unless reset:true."
                },
                "photographer": {
                    "type": "string",
                    "description": "Photographer name for credit (optional)."
                },
                "photographer_url": {
                    "type": "string",
                    "description": "Photographer profile link (optional)."
                },
                "reset": {
                    "type": "boolean",
                    "description": "Set true to ignore url and return to the default gradient."
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let reset = args
            .get("reset")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let url = args
            .get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if !reset && url.is_empty() {
            return Err(ToolError::Validation(
                "Provide a photo url, or set reset:true to return to the default.".to_string(),
            ));
        }

        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot change the desktop. The owner can pick a background from the desktop menu.".to_string(),
            ));
        }

        if !reset && !Self::allowed_image_url(url) {
            return Err(ToolError::Validation(
                "The background must be an Unsplash photo (images.unsplash.com) or an image on this server.".to_string(),
            ));
        }

        let mut photographer_url = args
            .get("photographer_url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("")
            .to_string();

        if !photographer_url.is_empty()
            && !photographer_url.starts_with("https://unsplash.com/")
            && !photographer_url.starts_with("https://www.unsplash.com/")
        {
            photographer_url = String::new();
        }

        let photo = if reset {
            Value::Null
        } else {
            let photographer = args
                .get("photographer")
                .and_then(|v| v.as_str())
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            let p_url = if photographer_url.is_empty() {
                None
            } else {
                Some(photographer_url)
            };

            json!({
                "full": url,
                "photographer": photographer,
                "photographer_url": p_url,
                "download_location": Value::Null
            })
        };

        ctx.set_setting("desktop_background".to_string(), photo.clone());

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "background": photo
        })))
    }
}

/// `desktop.set_theme`
pub struct DesktopSetThemeTool;

#[async_trait]
impl Tool for DesktopSetThemeTool {
    fn name(&self) -> &str {
        "desktop.set_theme"
    }

    fn description(&self) -> &str {
        "Set the desktop theme (light/dark/auto). Equivalent to choosing \"Change Theme…\" in the desktop context menu. The effect shows after the browser tab reloads."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "theme": {
                    "type": "string",
                    "description": "light, dark, or auto (follows the system preference)."
                }
            },
            "required": ["theme"]
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let theme = args
            .get("theme")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if !["light", "dark", "auto"].contains(&theme) {
            return Err(ToolError::Validation(format!(
                "Invalid theme: '{theme}'. Use light, dark, or auto."
            )));
        }

        ctx.set_setting(
            "desktop_theme".to_string(),
            Value::String(theme.to_string()),
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "theme": theme
        })))
    }
}
