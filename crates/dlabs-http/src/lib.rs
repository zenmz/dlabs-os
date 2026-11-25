//! HTTP server assembly, middleware, and route dispatch for DLabsOS.

pub mod ai_routes;
pub mod health;
pub mod jobs;
pub mod licensing_routes;
pub mod locale;
pub mod lock;
pub mod message;
pub mod origin;
pub mod packages;
pub mod p2p_routes;
pub mod preferences;
pub mod registry;
pub mod request_id;
pub mod router;
pub mod server;
pub mod shell;
pub mod static_files;
pub mod workspace;

pub use health::{CoreHealth, LegacyHealth, UpResponse, check_health};
pub use locale::{ResolvedLocale, locale_negotiation_middleware};
pub use message::{ApiError, ApiMessage, ValidationErrorResponse};
pub use origin::verify_browser_origin;
pub use registry::{RegisteredRoute, RouteRegistry};
pub use request_id::{RequestId, request_id_middleware};
pub use router::{AppState, create_app};
pub use server::run_server;
pub use shell::{BootPayload, ReverbBootConfig, render_shell_html, resolve_boot_payload};
pub use static_files::serve_static_file;
