wit_bindgen::generate!({
    world: "%package",
    path: "wit/dlabsos-plugin",
    generate_all,
    pub_export_macro: true,
    default_bindings_module: "::dlabs_plugin_sdk::bindings",
});
