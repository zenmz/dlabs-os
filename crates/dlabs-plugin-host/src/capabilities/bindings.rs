wasmtime::component::bindgen!({
    path: "../../wit/dlabsos-plugin",
    world: "%package",
    imports: {
        default: async,
    },
    exports: {
        default: async,
    },
    with: {
        "wasi:http": wasmtime_wasi_http::p2::bindings::http,
        "wasi:io": wasmtime_wasi::p2::bindings::io,
        "wasi:clocks": wasmtime_wasi::p2::bindings::clocks,
    }
});
