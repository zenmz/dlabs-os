use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::desktop_ascii::{self, DiagramBox, GridWidget};
use crate::tools::untrusted_line;
use crate::tools::widget::WIDGET_LAYOUT_SETTING;

/// Setting the window manager writes: `{windows: [{title, pluginSlug, x, y, width, height, zIndex, minimized}], viewport}`.
pub const WINDOW_LAYOUT_SETTING: &str = "window_layout";

pub const GRID_COLS: i64 = 24;
pub const GRID_ROWS: i64 = 14;
const RAIL_ROW_GAP: i64 = 1;

fn int(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    }
}

/// Geometry of every installed rail/overlay widget surface: the saved override, else the manifest default.
/// PHP port of `WidgetLayout::resolveAll`: rails sorted by `order`, then overlays, stacking rails one below the other.
pub fn resolve_widget_layout(widget_manifests: &[Value], saved: &Map<String, Value>) -> Map<String, Value> {
    struct Surface<'a> {
        key: String,
        id: String,
        kind: &'a str,
        order: i64,
        surface: &'a Value,
    }

    let mut rails = Vec::new();
    let mut overlays = Vec::new();
    for manifest in widget_manifests {
        let Some(slug) = manifest.get("slug").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        for surface in manifest.get("surfaces").and_then(Value::as_array).into_iter().flatten() {
            let kind = surface.get("kind").and_then(Value::as_str).unwrap_or_default();
            if kind != "rail" && kind != "overlay" {
                continue;
            }
            let id = match surface.get("id") {
                Some(Value::String(s)) => s.clone(),
                Some(other) if !other.is_null() => other.to_string(),
                _ => String::new(),
            };
            let entry = Surface {
                key: format!("{slug}:{id}"),
                id,
                kind,
                order: int(surface.get("order")).unwrap_or(0),
                surface,
            };
            if kind == "rail" {
                rails.push(entry);
            } else {
                overlays.push(entry);
            }
        }
    }
    // Stable, like `usort` on the equal `order` keys.
    rails.sort_by_key(|s| s.order);
    overlays.sort_by_key(|s| s.order);

    let mut layout = Map::new();
    let mut rail_row = 0;
    for Surface { key, id, kind, surface, .. } in rails.into_iter().chain(overlays) {
        let saved_entry = saved.get(&key);
        let over = |k: &str| saved_entry.and_then(|o| o.get(k));
        let grid = |k: &str| surface.get("grid").and_then(|g| g.get(k));

        let hidden = matches!(over("hidden"), Some(Value::Bool(true)));
        let col_span = int(over("colSpan")).or_else(|| int(grid("colSpan"))).unwrap_or(1);
        let row_span = int(over("rowSpan")).or_else(|| int(grid("rowSpan"))).unwrap_or(1);

        let (col, row) = match (int(over("col")), int(over("row"))) {
            (Some(col), Some(row)) => (col, row),
            _ if kind == "rail" => (GRID_COLS - col_span, rail_row),
            _ => match id.as_str() {
                "greeting" => (8, 3),
                "panel" => (6, 8),
                _ => (0, 0),
            },
        };

        // Hidden rails take no room in the stack, as on the desktop.
        if kind == "rail" && !hidden {
            rail_row += row_span + RAIL_ROW_GAP;
        }

        // a surface may omit its title; a tidied id reads better than the raw key
        let title = surface.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
            id.replace(['-', '_'], " ")
                .split(' ')
                .map(|w| {
                    let mut chars = w.chars();
                    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
                })
                .collect::<Vec<String>>()
                .join(" ")
        });
        layout.insert(
            key,
            json!({ "col": col, "row": row, "colSpan": col_span, "rowSpan": row_span, "title": title, "kind": kind, "hidden": hidden }),
        );
    }
    layout
}

/// `get_desktop_context`
pub struct GetDesktopContextTool;

#[async_trait]
impl Tool for GetDesktopContextTool {
    fn name(&self) -> &str {
        "get_desktop_context"
    }

    fn description(&self) -> &str {
        "Get the current DLabsOS desktop context: installed plugins, projects, open windows (plugin/widget) with position/size, the rail/overlay widget grid layout (Metrics cards, ai-chat panel, greeting, etc.), and 3 ASCII layout diagrams (`diagrams.windows` for windows/plugins only, `diagrams.widgets` for rail/overlay widgets only, `diagrams.full` combining windows + widgets + not-yet-opened plugins in the dock). Call when the user mentions \"desktop\", \"project\", \"window\", \"widget\", \"plugin\", \"position\"/\"layout\", or when you need the workspace state to answer accurately."
    }

    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let backend = ctx.backend();
        let installed = backend.installed_packages().await;
        let text = |m: &Value, k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
        let plugins: Vec<Value> = installed
            .plugins
            .iter()
            .map(|m| {
                let slug = text(m, "slug").unwrap_or_default();
                json!({
                    "slug": slug,
                    "name": text(m, "name").unwrap_or_else(|| slug.clone()),
                    "description": text(m, "description").unwrap_or_default(),
                })
            })
            .collect();

        let stored = backend.setting(WINDOW_LAYOUT_SETTING).await.unwrap_or(Value::Null);
        let windows: Vec<Value> = stored
            .get("windows")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|w| {
                let num = |k: &str| w.get(k).cloned().filter(|v| !v.is_null()).unwrap_or(json!(0));
                json!({
                    "title": untrusted_line(w.get("title").and_then(Value::as_str).unwrap_or_default(), 80),
                    "app": w.get("pluginSlug").cloned().filter(|v| !v.is_null()).unwrap_or(json!("")),
                    "x": num("x"),
                    "y": num("y"),
                    "width": num("width"),
                    "height": num("height"),
                    "zIndex": num("zIndex"),
                    "minimized": w.get("minimized").is_some_and(|v| v.as_bool().unwrap_or(false) || v.as_i64().is_some_and(|n| n != 0)),
                })
            })
            .collect();

        // plugins title their windows from content (a contact's nickname, a shared document), which members can write
        let names: Map<String, Value> = plugins.iter().map(|p| (p["slug"].as_str().unwrap_or_default().to_string(), p["name"].clone())).collect();
        let carries_content = windows.iter().any(|w| {
            let title = w["title"].as_str().unwrap_or_default();
            let app = w["app"].as_str().unwrap_or_default();
            !title.is_empty()
                && names.get(app).is_some_and(|name| title != untrusted_line(name.as_str().unwrap_or_default(), 80))
        });
        if carries_content {
            ctx.mark_tainted().await;
        }

        let viewport = stored.get("viewport").cloned().filter(|v| !v.is_null());
        let mut browser = Map::new();
        if !windows.is_empty() {
            let active = windows
                .iter()
                .filter(|w| !w["minimized"].as_bool().unwrap_or(false))
                .max_by(|a, b| a["zIndex"].as_f64().unwrap_or(0.0).total_cmp(&b["zIndex"].as_f64().unwrap_or(0.0)))
                .map(|w| w["title"].clone());
            browser.insert("windows".into(), json!(windows));
            if let Some(active) = active {
                browser.insert("activeWindow".into(), active);
            }
            if let Some(viewport) = &viewport {
                browser.insert("viewport".into(), viewport.clone());
            }
        }

        let saved = match backend.setting(WIDGET_LAYOUT_SETTING).await {
            Some(Value::Object(map)) => map,
            _ => Map::new(),
        };
        let layout = resolve_widget_layout(&installed.widgets, &saved);

        let projects = backend.projects().await.map_err(ToolError::Execution)?;
        let diagrams = diagrams(&windows, viewport.as_ref(), &layout, &plugins);

        let mut context = Map::new();
        if !plugins.is_empty() {
            context.insert("plugins".into(), json!(plugins));
        }
        if !projects.is_empty() {
            context.insert("projects".into(), json!(projects));
        }
        if !browser.is_empty() {
            context.insert("browser".into(), Value::Object(browser));
        }
        context.insert(
            "widgets".into(),
            json!({ "grid": { "cols": GRID_COLS, "rows": GRID_ROWS }, "layout": layout }),
        );
        if !diagrams.is_empty() {
            context.insert("diagrams".into(), Value::Object(diagrams));
        }
        Ok(ToolCallResult::json(&Value::Object(context)))
    }
}

/// The dock is a text list, not positioned boxes: no dock position data exists, so none is invented.
fn diagrams(windows: &[Value], viewport: Option<&Value>, layout: &Map<String, Value>, plugins: &[Value]) -> Map<String, Value> {
    let boxes: Vec<DiagramBox> = windows.iter().map(DiagramBox::from_window).collect();
    let viewport = viewport.and_then(|v| Some((v.get("width")?.as_f64()?, v.get("height")?.as_f64()?)));
    let widgets: Vec<GridWidget> = layout
        .iter()
        .map(|(key, w)| GridWidget {
            title: w.get("title").and_then(Value::as_str).unwrap_or(key).to_string(),
            col: w.get("col").and_then(Value::as_f64).unwrap_or(0.0),
            row: w.get("row").and_then(Value::as_f64).unwrap_or(0.0),
            col_span: w.get("colSpan").and_then(Value::as_f64).unwrap_or(1.0),
            row_span: w.get("rowSpan").and_then(Value::as_f64).unwrap_or(1.0),
        })
        .collect();
    let grid = Some((GRID_COLS as f64, GRID_ROWS as f64));
    let (w, h) = (desktop_ascii::DEFAULT_WIDTH, desktop_ascii::DEFAULT_HEIGHT);

    let mut full = desktop_ascii::render_full(&boxes, &widgets, grid, viewport, w, h);
    if !full.is_empty() {
        let open: Vec<&str> = windows.iter().filter_map(|w| w["app"].as_str()).filter(|s| !s.is_empty()).collect();
        let dock: Vec<&str> = plugins
            .iter()
            .filter_map(|p| p["slug"].as_str())
            .filter(|s| !s.is_empty() && !open.contains(s))
            .collect();
        if !dock.is_empty() {
            full.push_str(&format!("\n[dock, not opened: {}]", dock.join(", ")));
        }
    }

    let mut out = Map::new();
    for (key, diagram) in [
        ("windows", desktop_ascii::render(&boxes, viewport)),
        ("widgets", desktop_ascii::render_full(&[], &widgets, grid, None, w, h)),
        ("full", full),
    ] {
        if !diagram.is_empty() {
            out.insert(key.into(), Value::String(diagram));
        }
    }
    out
}
