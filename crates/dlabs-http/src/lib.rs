//! HTTP server assembly, middleware, and route dispatch for DLabsOS.

pub mod health;
pub mod locale;
pub mod message;
pub mod origin;
pub mod registry;
pub mod request_id;
pub mod router;
pub mod server;

pub use health::{CoreHealth, LegacyHealth, UpResponse, check_health};
pub use locale::{ResolvedLocale, locale_negotiation_middleware};
pub use message::{ApiError, ApiMessage, ValidationErrorResponse};
pub use origin::verify_browser_origin;
pub use registry::{RegisteredRoute, RouteRegistry};
pub use request_id::{RequestId, request_id_middleware};
pub use router::{AppState, create_app};
pub use server::run_server;
