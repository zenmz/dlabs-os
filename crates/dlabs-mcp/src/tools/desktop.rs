use async_trait::async_trait;
use serde_json::{json, Value};

use crate::backend::InstalledPackages;
use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::{backend_error, text_arg, truthy_arg};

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
        let backend = ctx.backend();
        let background = backend.setting("desktop_background").await.unwrap_or(Value::Null);
        let glass = backend.setting("desktop_glass").await.unwrap_or(Value::Null);
        let theme = backend
            .setting("desktop_theme")
            .await
            .filter(|v| !v.is_null())
            .unwrap_or_else(|| json!("auto"));

        Ok(ToolCallResult::json(&json!({
            "background": background,
            "theme": theme,
            "glass": glass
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
        let installed = ctx.backend().installed_packages().await;
        let plugins = InstalledPackages::slugs(&installed.plugins);
        let widgets = InstalledPackages::slugs(&installed.widgets);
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

    /// The desktop loads this URL on every page view, so only the wallpaper provider's image hosts (or this server) may serve it.
    pub fn allowed_image_url(url: &str) -> bool {
        if url.starts_with('/') && !url.starts_with("//") {
            return true;
        }
        let Ok(parsed) = reqwest::Url::parse(url) else {
            return false;
        };
        parsed.scheme() == "https"
            && parsed.host_str().is_some_and(|host| Self::IMAGE_HOSTS.contains(&host))
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.port().is_none()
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
        let reset = truthy_arg(args, "reset");
        let url = text_arg(args, "url").trim().to_string();

        if !reset && url.is_empty() {
            return Err(ToolError::Validation(
                "Provide a photo url, or set reset:true to return to the default.".to_string(),
            ));
        }
        if ctx.tracked_taint() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot change the desktop. The owner can pick a background from the desktop menu.".to_string(),
            ));
        }
        if !reset && !Self::allowed_image_url(&url) {
            return Err(ToolError::Validation(
                "The background must be an Unsplash photo (images.unsplash.com) or an image on this server.".to_string(),
            ));
        }

        let photographer_url = text_arg(args, "photographer_url").trim().to_string();
        let photographer_url = (photographer_url.starts_with("https://unsplash.com/")
            || photographer_url.starts_with("https://www.unsplash.com/"))
        .then_some(photographer_url);

        let photo = if reset {
            Value::Null
        } else {
            let photographer = text_arg(args, "photographer").trim().to_string();
            json!({
                "full": url,
                "photographer": (!photographer.is_empty()).then_some(photographer),
                "photographer_url": photographer_url,
                "download_location": Value::Null
            })
        };

        ctx.backend()
            .put_setting("desktop_background", &photo)
            .await
            .map_err(backend_error)?;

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
        let theme = text_arg(args, "theme").trim().to_string();

        if !["light", "dark", "auto"].contains(&theme.as_str()) {
            return Err(ToolError::Validation(format!(
                "Invalid theme: '{theme}'. Use light, dark, or auto."
            )));
        }

        ctx.backend()
            .put_setting("desktop_theme", &json!(theme))
            .await
            .map_err(backend_error)?;

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "theme": theme
        })))
    }
}
