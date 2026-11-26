pub mod desktop_icons;
pub mod dock_order;
pub mod package_guard;
pub mod sidebar_widths;
pub mod updater;
pub mod widget_layout;
pub mod window_layout;

pub use desktop_icons::{DesktopIcon, DesktopIconsManager};
pub use dock_order::DockOrderManager;
pub use package_guard::PackageRepoGuard;
pub use sidebar_widths::SidebarWidthsManager;
pub use widget_layout::{WidgetGridEntry, WidgetLayoutManager};
pub use window_layout::{WindowLayoutManager, WindowState};
