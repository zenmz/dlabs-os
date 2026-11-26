//! ASCII box diagrams of the desktop: windows in pixel space, grid widgets scaled into it and kept below windows.

use serde_json::Value;

/// One box to draw, in viewport pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramBox {
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z_index: f64,
    pub minimized: bool,
}

impl DiagramBox {
    /// A window entry of `browser.windows` (`title`, `x`, `y`, `width`, `height`, `zIndex`, `minimized`).
    pub fn from_window(window: &Value) -> Self {
        let num = |key: &str| window.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        Self {
            title: window.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
            x: num("x"),
            y: num("y"),
            width: num("width"),
            height: num("height"),
            z_index: num("zIndex"),
            minimized: window.get("minimized").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

/// A grid widget: `col`, `row`, `colSpan`, `rowSpan`, optional `title`.
#[derive(Debug, Clone, PartialEq)]
pub struct GridWidget {
    pub title: String,
    pub col: f64,
    pub row: f64,
    pub col_span: f64,
    pub row_span: f64,
}

pub const DEFAULT_WIDTH: usize = 60;
pub const DEFAULT_HEIGHT: usize = 20;

pub fn render(windows: &[DiagramBox], viewport: Option<(f64, f64)>) -> String {
    render_full(windows, &[], None, viewport, DEFAULT_WIDTH, DEFAULT_HEIGHT)
}

/// Windows plus grid widgets on one canvas; `grid` is the widget grid `(cols, rows)`.
pub fn render_full(
    windows: &[DiagramBox],
    widgets: &[GridWidget],
    grid: Option<(f64, f64)>,
    viewport: Option<(f64, f64)>,
    width: usize,
    height: usize,
) -> String {
    let visible: Vec<&DiagramBox> = windows.iter().filter(|w| !w.minimized).collect();
    let (vw, vh) = resolve_viewport(&visible, viewport, grid);

    let mut all: Vec<DiagramBox> = Vec::new();
    if let Some((cols, rows)) = grid.filter(|_| !widgets.is_empty()) {
        let (cols, rows) = (cols.max(1.0), rows.max(1.0));
        for widget in widgets {
            all.push(DiagramBox {
                title: widget.title.clone(),
                x: widget.col / cols * vw,
                y: widget.row / rows * vh,
                width: widget.col_span.trunc().max(1.0) / cols * vw,
                height: widget.row_span.trunc().max(1.0) / rows * vh,
                z_index: -1.0,
                minimized: false,
            });
        }
    }
    all.extend(visible.into_iter().cloned());
    if all.is_empty() || width == 0 || height == 0 {
        return String::new();
    }

    let mut canvas = vec![vec![' '; width]; height];
    // low z first so higher windows overwrite overlapping cells
    all.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    for item in &all {
        draw(&mut canvas, item, vw, vh);
    }

    canvas
        .iter()
        .map(|row| row.iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn resolve_viewport(windows: &[&DiagramBox], viewport: Option<(f64, f64)>, grid: Option<(f64, f64)>) -> (f64, f64) {
    if let Some((w, h)) = viewport.filter(|(w, h)| *w != 0.0 && *h != 0.0) {
        return (w, h);
    }
    // no windows but widgets to draw: the widget grid itself is a 1:1 viewport
    if let (true, Some((cols, rows))) = (windows.is_empty(), grid) {
        return (cols.max(1.0), rows.max(1.0));
    }
    let max_x = windows.iter().map(|w| w.x + w.width).fold(0.0, f64::max);
    let max_y = windows.iter().map(|w| w.y + w.height).fold(0.0, f64::max);
    (max_x.max(1.0), max_y.max(1.0))
}

fn draw(canvas: &mut [Vec<char>], item: &DiagramBox, vw: f64, vh: f64) {
    let (gw, gh) = (canvas[0].len() as i64, canvas.len() as i64);
    let (sx, sy) = (gw as f64 / vw, gh as f64 / vh);

    let mut left = ((item.x * sx).round() as i64).clamp(0, gw - 1);
    let mut top = ((item.y * sy).round() as i64).clamp(0, gh - 1);
    // the end edge comes from the absolute position, so touching boxes never round onto the same cell
    let mut right = (((item.x + item.width) * sx).round() as i64 - 1).clamp(0, gw - 1);
    let mut bottom = (((item.y + item.height) * sy).round() as i64 - 1).clamp(0, gh - 1);

    if right <= left {
        left = (right - 1).max(0);
        right = (left + 1).min(gw - 1);
    }
    if bottom <= top {
        top = (bottom - 1).max(0);
        bottom = (top + 1).min(gh - 1);
    }

    for row in top..=bottom {
        for col in left..=right {
            let edge_row = row == top || row == bottom;
            let edge_col = col == left || col == right;
            canvas[row as usize][col as usize] = match (edge_row, edge_col) {
                (true, true) if row == top && col == left => '┌',
                (true, true) if row == top => '┐',
                (true, true) if col == left => '└',
                (true, true) => '┘',
                (true, false) => '─',
                (false, true) => '│',
                (false, false) => ' ',
            };
        }
    }

    let room = (right - left - 1).max(0) as usize;
    for (offset, ch) in item.title.chars().take(room).enumerate() {
        let col = left + 1 + offset as i64;
        if col < right {
            canvas[top as usize][col as usize] = ch;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(title: &str, x: f64, y: f64, w: f64, h: f64, z: f64, minimized: bool) -> DiagramBox {
        DiagramBox { title: title.into(), x, y, width: w, height: h, z_index: z, minimized }
    }

    fn widget(title: &str, col: f64, row: f64, col_span: f64, row_span: f64) -> GridWidget {
        GridWidget { title: title.into(), col, row, col_span, row_span }
    }

    #[test]
    fn single_window_is_drawn_as_a_box() {
        let d = render(&[window("Metrics", 0.0, 0.0, 400.0, 200.0, 1.0, false)], Some((800.0, 400.0)));
        let first = d.lines().next().unwrap();
        assert!(first.starts_with('┌'));
        assert!(first.contains("Metrics"));
    }

    #[test]
    fn higher_z_window_overwrites_overlap() {
        let d = render(
            &[window("Back", 0.0, 0.0, 400.0, 400.0, 1.0, false), window("Front", 100.0, 100.0, 400.0, 400.0, 2.0, false)],
            Some((800.0, 800.0)),
        );
        assert!(d.contains("Front"));
    }

    #[test]
    fn minimized_and_empty_yield_nothing() {
        assert_eq!(render(&[window("Hidden", 0.0, 0.0, 400.0, 200.0, 1.0, true)], Some((800.0, 400.0))), "");
        assert_eq!(render(&[], Some((800.0, 400.0))), "");
    }

    #[test]
    fn widgets_share_the_canvas_and_stay_below_windows() {
        let grid = Some((24.0, 14.0));
        let d = render_full(&[], &[widget("CPU", 18.0, 0.0, 6.0, 2.0)], grid, None, 60, 20);
        assert!(d.contains("CPU"));

        let d = render_full(
            &[window("DWebEnv", 0.0, 0.0, 800.0, 400.0, 9.0, false)],
            &[widget("AiChat", 0.0, 0.0, 24.0, 14.0)],
            grid,
            Some((800.0, 400.0)),
            60,
            20,
        );
        assert!(d.contains("DWebEnv"));
        assert!(!d.contains("AiChat"));

        let d = render_full(&[], &[widget("Greeting", 8.0, 0.0, 7.0, 5.0)], grid, None, 60, 20);
        assert!(d.contains("Greeting"));
    }

    #[test]
    fn adjacent_widgets_keep_their_own_borders() {
        let d = render_full(
            &[],
            &[widget("A", 0.0, 0.0, 4.0, 2.0), widget("B", 0.0, 2.0, 4.0, 2.0)],
            Some((4.0, 4.0)),
            None,
            4,
            4,
        );
        let lines: Vec<&str> = d.lines().collect();
        assert!(lines[1].starts_with('└'));
        assert!(lines[2].starts_with('┌'));
    }

    #[test]
    fn boxes_at_the_canvas_edges_stay_in_bounds() {
        let d = render(&[window("Edge", 780.0, 0.0, 20.0, 200.0, 1.0, false)], Some((800.0, 400.0)));
        assert!(d.lines().all(|l| l.chars().count() <= 60));
        let d = render(&[window("Edge", 0.0, 380.0, 100.0, 20.0, 1.0, false)], Some((800.0, 400.0)));
        assert!(d.lines().count() <= 20);
    }
}
