wit_bindgen::generate!({
    world: "%package",
    path: "../../../wit/dlabsos-plugin",
    generate_all,
});

use dlabsos::plugin::bus;
use dlabsos::plugin::core;
use dlabsos::plugin::db;
use dlabsos::plugin::files;
use dlabsos::plugin::http_client;
use dlabsos::plugin::i18n;
use dlabsos::plugin::kv;
use dlabsos::plugin::licensing;
use dlabsos::plugin::log;
use dlabsos::plugin::p2p;
use dlabsos::plugin::packages;
use dlabsos::plugin::process;
use dlabsos::plugin::realtime;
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
        } else if path.contains("/cap/process") {
            let program = if path.contains("prog=disallowed") {
                "disallowed_bin"
            } else {
                "git"
            };

            let args = if path.contains("args=disallowed") {
                vec!["push".to_string(), "origin".to_string()]
            } else {
                vec!["status".to_string(), "--porcelain".to_string()]
            };

            let cwd = if path.contains("cwd=projects") {
                Some("projects".to_string())
            } else {
                None
            };

            match process::run(program, &args, cwd.as_deref()) {
                Ok(out) => {
                    send_json(
                        response_out,
                        200,
                        format!(
                            "{{\"status\":\"ok\",\"exit_code\":{},\"stdout\":\"{}\"}}",
                            out.exit_code,
                            out.stdout.replace('\"', "\\\"").replace('\n', "\\n")
                        )
                        .as_bytes(),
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
        } else if path.contains("/cap/http-client") {
            let url = if path.contains("host=disallowed") {
                "http://disallowed.example.com/api".to_string()
            } else if let Some(idx) = path.find("port=") {
                let port_str = &path[idx + 5..];
                let port = port_str.split('&').next().unwrap_or("3050");
                format!("http://127.0.0.1:{port}/health")
            } else {
                "http://127.0.0.1:3050/health".to_string()
            };

            match http_client::send("GET", &url, &[], None) {
                Ok(resp) => {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"status\":\"ok\",\"http_status\":{}}}", resp.status).as_bytes(),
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
        } else if path.contains("/cap/realtime") {
            let channel = if path.contains("channel=disallowed") {
                "disallowed:channel"
            } else {
                "plugin:test-pkg:feed"
            };

            match realtime::publish(channel, "update", "{\"metric\":100}") {
                Ok(_) => {
                    send_json(response_out, 200, b"{\"status\":\"ok\"}");
                }
                Err(e) => {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"error\":\"{e}\"}}").as_bytes(),
                    );
                }
            }
        } else if path.contains("/cap/bus") {
            if path.contains("action=enqueue-soon") {
                match bus::enqueue("echo", "{\"n\":1}", Some(1)) {
                    Ok(id) => send_json(
                        response_out,
                        200,
                        format!("{{\"status\":\"ok\",\"job_id\":\"{id}\"}}").as_bytes(),
                    ),
                    Err(e) => send_json(
                        response_out,
                        200,
                        format!("{{\"error\":{}}}", json_str(&e)).as_bytes(),
                    ),
                }
            } else if path.contains("action=enqueue") {
                match bus::enqueue("sync_task", "{\"all\":true}", Some(10)) {
                    Ok(id) => {
                        send_json(
                            response_out,
                            200,
                            format!("{{\"status\":\"ok\",\"job_id\":\"{id}\"}}").as_bytes(),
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
            } else {
                match bus::publish("data_imported", "{\"rows\":10}") {
                    Ok(_) => {
                        send_json(response_out, 200, b"{\"status\":\"ok\"}");
                    }
                    Err(e) => {
                        send_json(
                            response_out,
                            200,
                            format!("{{\"error\":\"{e}\"}}").as_bytes(),
                        );
                    }
                }
            }
        } else if path.contains("/cap/p2p-doc") {
            let topic = path
                .split("topic=")
                .nth(1)
                .and_then(|s| s.split('&').next())
                .unwrap_or("test-topic");
            if path.contains("action=join") {
                match p2p::doc_join(topic, &[]) {
                    Ok(_) => send_json(response_out, 200, b"{\"status\":\"ok\"}"),
                    Err(e) => send_json(
                        response_out,
                        200,
                        format!("{{\"error\":{}}}", json_str(&e)).as_bytes(),
                    ),
                }
            } else if path.contains("action=roundtrip") {
                let res: Result<Vec<(String, String)>, String> = (|| {
                    p2p::doc_join(topic, &[])?;
                    p2p::doc_put(topic, "a", "1")?;
                    p2p::doc_put_many(
                        topic,
                        &[
                            ("b".to_string(), "2".to_string()),
                            ("c".to_string(), "3".to_string()),
                        ],
                    )?;
                    p2p::doc_delete(topic, "b")?;
                    p2p::doc_entries(topic)
                })();
                match res {
                    Ok(entries) => {
                        let pairs: Vec<String> = entries
                            .into_iter()
                            .map(|(k, v)| format!("[{},{}]", json_str(&k), json_str(&v)))
                            .collect();
                        send_json(
                            response_out,
                            200,
                            format!("{{\"status\":\"ok\",\"entries\":[{}]}}", pairs.join(",")).as_bytes(),
                        );
                    }
                    Err(e) => send_json(
                        response_out,
                        200,
                        format!("{{\"error\":{}}}", json_str(&e)).as_bytes(),
                    ),
                }
            } else {
                match p2p::doc_entries(topic) {
                    Ok(entries) => {
                        let pairs: Vec<String> = entries
                            .into_iter()
                            .map(|(k, v)| format!("[{},{}]", json_str(&k), json_str(&v)))
                            .collect();
                        send_json(
                            response_out,
                            200,
                            format!("{{\"status\":\"ok\",\"entries\":[{}]}}", pairs.join(",")).as_bytes(),
                        );
                    }
                    Err(e) => send_json(
                        response_out,
                        200,
                        format!("{{\"error\":{}}}", json_str(&e)).as_bytes(),
                    ),
                }
            }
        } else if path.contains("/cap/p2p") {
            if path.contains("action=mailbox") {
                match p2p::mailbox_send("recipient-endpoint", "chat", b"hello peer") {
                    Ok(_) => send_json(response_out, 200, b"{\"status\":\"ok\"}"),
                    Err(e) => {
                        send_json(response_out, 200, format!("{{\"error\":\"{e}\"}}").as_bytes())
                    }
                }
            } else {
                let id = p2p::identity();
                if id == "permission-denied: p2p" {
                    send_json(response_out, 200, b"{\"error\":\"permission-denied: p2p\"}");
                } else {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"status\":\"ok\",\"identity\":\"{id}\"}}").as_bytes(),
                    );
                }
            }
        } else if path.contains("/cap/licensing") {
            if path.contains("action=verify") {
                let valid = licensing::verify_signature(
                    b"test data",
                    &[0u8; 64],
                    "0000000000000000000000000000000000000000000000000000000000000000",
                );
                send_json(
                    response_out,
                    200,
                    format!("{{\"status\":\"ok\",\"valid\":{valid}}}").as_bytes(),
                );
            } else {
                let target_slug = if path.contains("pkg=other") {
                    "other-pkg"
                } else {
                    "test-batch3-granted"
                };
                let status = licensing::get_status(target_slug);
                if !status.valid && status.tier == "none" {
                    send_json(
                        response_out,
                        200,
                        format!("{{\"error\":\"permission-denied: licensing:{target_slug}\"}}")
                            .as_bytes(),
                    );
                } else {
                    send_json(
                        response_out,
                        200,
                        format!(
                            "{{\"status\":\"ok\",\"valid\":{},\"tier\":\"{}\"}}",
                            status.valid, status.tier
                        )
                        .as_bytes(),
                    );
                }
            }
        } else if path.contains("/cap/core") {
            if path.contains("action=update_task") {
                match core::update_task("task-1", "completed") {
                    Ok(_) => send_json(response_out, 200, b"{\"status\":\"ok\"}"),
                    Err(e) => {
                        send_json(response_out, 200, format!("{{\"error\":\"{e}\"}}").as_bytes())
                    }
                }
            } else if path.contains("action=get_task") {
                match core::get_task("task-1") {
                    Some(t) => send_json(
                        response_out,
                        200,
                        format!(
                            "{{\"status\":\"ok\",\"id\":\"{}\",\"title\":\"{}\",\"task_status\":\"{}\"}}",
                            t.id, t.title, t.status
                        )
                        .as_bytes(),
                    ),
                    None => send_json(response_out, 200, b"{\"error\":\"permission-denied: core\"}"),
                }
            } else {
                let projects = core::get_projects();
                send_json(
                    response_out,
                    200,
                    format!("{{\"status\":\"ok\",\"count\":{}}}", projects.len()).as_bytes(),
                );
            }
        } else if path.contains("/cap/packages") {
            let target = if path.contains("target=disallowed") {
                "disallowed-pkg"
            } else {
                "test-pkg-b"
            };
            match packages::call(target, "my_extension", "echo", "{\"ping\":\"pong\"}") {
                Ok(res) => send_json(
                    response_out,
                    200,
                    format!("{{\"status\":\"ok\",\"result\":{res}}}").as_bytes(),
                ),
                Err(e) => {
                    send_json(response_out, 200, format!("{{\"error\":\"{e}\"}}").as_bytes())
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

/// Encodes `s` as a JSON string literal.
fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Reports each guest invocation on the bus so host tests can observe delivery.
fn report(kind: &str, name: &str, payload_json: &str) -> Result<(), String> {
    if name == "fail" {
        return Err(format!("{kind} forced failure"));
    }
    bus::publish(
        kind,
        &format!("{{\"name\":{},\"payload\":{}}}", json_str(name), json_str(payload_json)),
    )
}

impl EventsGuest for MyGuest {
    fn on_event(name: String, payload_json: String) -> Result<(), String> {
        report("event-seen", &name, &payload_json)
    }
}

impl JobsGuest for MyGuest {
    fn run_job(name: String, payload_json: String) -> Result<String, String> {
        report("job-ran", &name, &payload_json)?;
        Ok("{}".to_string())
    }
}

impl ExtensionsGuest for MyGuest {
    fn call(point: String, method: String, input_json: String) -> Result<String, String> {
        Ok(format!(
            "{{\"point\":\"{point}\",\"method\":\"{method}\",\"echo\":{input_json}}}"
        ))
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
