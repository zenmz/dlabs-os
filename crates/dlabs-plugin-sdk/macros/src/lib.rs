use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, parse_macro_input};

/// Macro to export a plugin package entrypoint.
///
/// Applied to a function returning a `dlabs_plugin_sdk::Package`:
/// ```rust,ignore
/// #[dlabs_plugin_sdk::package]
/// fn init() -> Package {
///     Package::new()
/// }
/// ```
#[proc_macro_attribute]
pub fn package(_args: TokenStream, item: TokenStream) -> TokenStream {
    let input_fn = parse_macro_input!(item as ItemFn);
    let fn_name = &input_fn.sig.ident;

    let expanded = quote! {
        #input_fn

        ::dlabs_plugin_sdk::export_package!(#fn_name);
    };

    TokenStream::from(expanded)
}
