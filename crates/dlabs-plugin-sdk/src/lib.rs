pub mod api_error;
pub mod bindings;
pub mod capabilities;
pub mod events;
pub mod extensions;
pub mod http;
pub mod jobs;
pub mod lifecycle;
pub mod mcp;
pub mod package;
pub mod prelude;
pub mod testing;

pub use api_error::{ApiError, ApiMessage};
pub use bindings::export;
pub use http::{
    FromRequest, Handler, Headers, IntoResponse, Json, Locale, Method, Path, Query, RawBody,
    Request, Response, Router,
};
pub use mcp::{McpAnnotations, ToolDef, ToolResult};
pub use package::Package;

#[cfg(feature = "macros")]
pub use dlabs_plugin_sdk_macros::package;

#[macro_export]
macro_rules! export_package {
    ($init_fn:ident) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            struct __DlabsGuest;

            static __PACKAGE_INSTANCE: std::sync::OnceLock<$crate::Package> =
                std::sync::OnceLock::new();

            fn __get_package() -> &'static $crate::Package {
                __PACKAGE_INSTANCE.get_or_init($init_fn)
            }

            impl $crate::bindings::exports::wasi::http::incoming_handler::Guest for __DlabsGuest {
                fn handle(
                    request: $crate::bindings::wasi::http::types::IncomingRequest,
                    response_out: $crate::bindings::wasi::http::types::ResponseOutparam,
                ) {
                    $crate::http::handle_wasi_http(__get_package(), request, response_out);
                }
            }

            impl $crate::bindings::exports::dlabsos::plugin::lifecycle::Guest for __DlabsGuest {
                fn install() -> Result<(), String> {
                    __get_package().lifecycle_install()
                }
                fn upgrade(from_version: String) -> Result<(), String> {
                    __get_package().lifecycle_upgrade(&from_version)
                }
                fn uninstall() -> Result<(), String> {
                    __get_package().lifecycle_uninstall()
                }
                fn boot() -> Result<(), String> {
                    __get_package().lifecycle_boot()
                }
            }

            impl $crate::bindings::exports::dlabsos::plugin::jobs::Guest for __DlabsGuest {
                fn run_job(name: String, payload_json: String) -> Result<String, String> {
                    __get_package().run_job(&name, &payload_json)
                }
            }

            impl $crate::bindings::exports::dlabsos::plugin::events::Guest for __DlabsGuest {
                fn on_event(name: String, payload_json: String) -> Result<(), String> {
                    __get_package().on_event(&name, &payload_json)
                }
            }

            impl $crate::bindings::exports::dlabsos::plugin::mcp::Guest for __DlabsGuest {
                fn list_tools() -> Vec<$crate::bindings::exports::dlabsos::plugin::mcp::ToolDef> {
                    __get_package().list_mcp_tools()
                }
                fn call_tool(
                    name: String,
                    args_json: String,
                ) -> $crate::bindings::exports::dlabsos::plugin::mcp::ToolResult {
                    __get_package().call_mcp_tool(&name, &args_json)
                }
            }

            impl $crate::bindings::exports::dlabsos::plugin::extensions::Guest for __DlabsGuest {
                fn call(
                    point: String,
                    method: String,
                    input_json: String,
                ) -> Result<String, String> {
                    __get_package().call_extension(&point, &method, &input_json)
                }
            }

            $crate::export!(__DlabsGuest);
        };
    };
}
