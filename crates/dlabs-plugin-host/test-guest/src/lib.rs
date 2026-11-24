wit_bindgen::generate!({
    world: "%package",
    path: "../../../wit/dlabsos-plugin",
    generate_all,
});

use exports::dlabsos::plugin::events::Guest as EventsGuest;
use exports::dlabsos::plugin::extensions::Guest as ExtensionsGuest;
use exports::dlabsos::plugin::jobs::Guest as JobsGuest;
use exports::dlabsos::plugin::lifecycle::Guest as LifecycleGuest;
use exports::dlabsos::plugin::mcp::{Guest as McpGuest, ToolDef, ToolResult};
use exports::wasi::http::incoming_handler::Guest as HttpGuest;
use wasi::http::types::{
    Fields, IncomingRequest, OutgoingBody, OutgoingResponse, ResponseOutparam,
};

struct MyGuest;

impl HttpGuest for MyGuest {
    fn handle(request: IncomingRequest, response_out: ResponseOutparam) {
        let path = request.path_with_query().unwrap_or_default();

        if path.contains("/trap") {
            panic!("Intentional guest panic for trap test");
        }

        if path.contains("/infinite") {
            #[allow(clippy::empty_loop)]
            loop {}
        }

        if path.contains("/sse") {
            let headers = Fields::new();
            headers
                .append(
                    &"content-type".to_string(),
                    &b"text/event-stream; charset=utf-8".to_vec(),
                )
                .unwrap();
            headers
                .append(&"cache-control".to_string(), &b"no-cache".to_vec())
                .unwrap();
            let resp = OutgoingResponse::new(headers);
            resp.set_status_code(200).unwrap();

            let body = resp.body().unwrap();
            ResponseOutparam::set(response_out, Ok(resp));

            let stream = body.write().unwrap();
            stream
                .blocking_write_and_flush(b"event: message\ndata: {\"msg\":\"hello\"}\n\n")
                .unwrap();
            stream
                .blocking_write_and_flush(b"event: update\ndata: {\"count\":42}\n\n")
                .unwrap();
            drop(stream);
            OutgoingBody::finish(body, None).unwrap();
        } else {
            let headers = Fields::new();
            headers
                .append(
                    &"content-type".to_string(),
                    &b"application/json".to_vec(),
                )
                .unwrap();
            let resp = OutgoingResponse::new(headers);
            resp.set_status_code(200).unwrap();

            let body = resp.body().unwrap();
            ResponseOutparam::set(response_out, Ok(resp));

            let stream = body.write().unwrap();
            let json = b"{\"message\":\"hello from test guest\",\"status\":\"ok\"}";
            stream.blocking_write_and_flush(json).unwrap();
            drop(stream);
            OutgoingBody::finish(body, None).unwrap();
        }
    }
}

impl LifecycleGuest for MyGuest {
    fn install() -> Result<(), String> {
        Ok(())
    }
    fn upgrade(_from_version: String) -> Result<(), String> {
        Ok(())
    }
    fn uninstall() -> Result<(), String> {
        Ok(())
    }
    fn boot() -> Result<(), String> {
        Ok(())
    }
}

impl EventsGuest for MyGuest {
    fn on_event(_name: String, _payload_json: String) -> Result<(), String> {
        Ok(())
    }
}

impl JobsGuest for MyGuest {
    fn run_job(_name: String, _payload_json: String) -> Result<String, String> {
        Ok("{}".to_string())
    }
}

impl ExtensionsGuest for MyGuest {
    fn call(_point: String, _method: String, _input_json: String) -> Result<String, String> {
        Ok("{}".to_string())
    }
}

impl McpGuest for MyGuest {
    fn list_tools() -> Vec<ToolDef> {
        Vec::new()
    }
    fn call_tool(_name: String, _args_json: String) -> ToolResult {
        ToolResult {
            content: "{}".to_string(),
            is_error: false,
        }
    }
}

export!(MyGuest);
