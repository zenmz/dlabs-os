wit_bindgen::generate!({
    world: "%package",
    path: "../../../wit/dlabsos-plugin",
    generate_all,
});

use dlabsos::plugin::db;
use dlabsos::plugin::files;
use dlabsos::plugin::i18n;
use dlabsos::plugin::kv;
use dlabsos::plugin::log;
use dlabsos::plugin::secrets;
use dlabsos::plugin::settings;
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

fn send_json(response_out: ResponseOutparam, status: u16, json: &[u8]) {
    let headers = Fields::new();
    headers
        .append(
            &"content-type".to_string(),
            &b"application/json".to_vec(),
        )
        .unwrap();
    let resp = OutgoingResponse::new(headers);
    resp.set_status_code(status).unwrap();

    let body = resp.body().unwrap();
    ResponseOutparam::set(response_out, Ok(resp));

    let stream = body.write().unwrap();
    stream.blocking_write_and_flush(json).unwrap();
    drop(stream);
    OutgoingBody::finish(body, None).unwrap();
}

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
        } else if path.contains("/cap/db") {
            let table_res = db::execute(
                "CREATE TABLE IF NOT EXISTS guest_items (id INTEGER PRIMARY KEY, name TEXT);",
                &[],
            );
            if let Err(e) = table_res {
                send_json(
                    response_out,
                    200,
                    format!("{{\"error\":\"{e}\"}}").as_bytes(),
                );
                return;
            }

            let insert_res = db::execute(
                "INSERT INTO guest_items (name) VALUES (?);",
                &["guest_widget".to_string()],
            );
            if let Err(e) = insert_res {
                send_json(
                    response_out,
                    200,
                    format!("{{\"error\":\"{e}\"}}").as_bytes(),
                );
                return;
            }

            let query_res = db::query(
                "SELECT id, name FROM guest_items WHERE name = ?;",
                &["guest_widget".to_string()],
            );
            match query_res {
                Ok(rows) => {
                    let count = rows.len();
                    send_json(
                        response_out,
                        200,
                        format!("{{\"status\":\"ok\",\"count\":{count}}}").as_bytes(),
                    );
                }
                Err(e) => {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"error\":\"{e}\"}}").as_bytes(),
                    );
                }
            }
        } else if path.contains("/cap/kv") {
            if let Err(e) = kv::set("guest_key", "guest_value", Some(60)) {
                send_json(
                    response_out,
                    200,
                    format!("{{\"error\":\"{e}\"}}").as_bytes(),
                );
                return;
            }

            let val = kv::get("guest_key").unwrap_or_default();
            let _ = kv::delete("guest_key");
            send_json(
                response_out,
                200,
                format!("{{\"status\":\"ok\",\"value\":\"{val}\"}}").as_bytes(),
            );
        } else if path.contains("/cap/settings") {
            let key = if path.contains("key=secret") {
                "secret_key"
            } else {
                "node_id"
            };
            match settings::get(key) {
                Some(v) => send_json(
                    response_out,
                    200,
                    format!("{{\"status\":\"ok\",\"value\":\"{v}\"}}").as_bytes(),
                ),
                None => send_json(
                    response_out,
                    200,
                    b"{\"status\":\"not_found_or_denied\",\"value\":null}",
                ),
            }
        } else if path.contains("/cap/log") {
            log::log(log::Level::Info, "Structured log from guest component");
            send_json(response_out, 200, b"{\"status\":\"ok\"}");
        } else if path.contains("/cap/i18n") {
            let translated = i18n::translate("messages.welcome", None, Some("en"));
            send_json(
                response_out,
                200,
                format!("{{\"status\":\"ok\",\"translated\":\"{translated}\"}}").as_bytes(),
            );
        } else if path.contains("/cap/files") {
            let scope = if path.contains("scope=projects") {
                "projects"
            } else {
                "data"
            };

            if let Err(e) = files::write(scope, "guest_file.txt", b"guest component file") {
                send_json(
                    response_out,
                    200,
                    format!("{{\"error\":\"{e}\"}}").as_bytes(),
                );
                return;
            }

            match files::read(scope, "guest_file.txt") {
                Ok(bytes) => {
                    let s = String::from_utf8_lossy(&bytes);
                    let _ = files::delete(scope, "guest_file.txt");
                    send_json(
                        response_out,
                        200,
                        format!("{{\"status\":\"ok\",\"content\":\"{s}\"}}").as_bytes(),
                    );
                }
                Err(e) => {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"error\":\"{e}\"}}").as_bytes(),
                    );
                }
            }
        } else if path.contains("/cap/secrets") {
            match secrets::encrypt("guest secret message") {
                Ok(ciphertext) => match secrets::decrypt(&ciphertext) {
                    Ok(plain) => {
                        send_json(
                            response_out,
                            200,
                            format!("{{\"status\":\"ok\",\"decrypted\":\"{plain}\"}}").as_bytes(),
                        );
                    }
                    Err(e) => {
                        send_json(
                            response_out,
                            200,
                            format!("{{\"error\":\"{e}\"}}").as_bytes(),
                        );
                    }
                },
                Err(e) => {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"error\":\"{e}\"}}").as_bytes(),
                    );
                }
            }
        } else {
            send_json(
                response_out,
                200,
                b"{\"message\":\"hello from test guest\",\"status\":\"ok\"}",
            );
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
