#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_plugin_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct TestItem {
    id: i64,
    name: String,
}

#[derive(Debug, Deserialize)]
struct CreateReq {
    name: String,
}

#[derive(Debug, Deserialize)]
struct FilterQuery {
    category: String,
}

#[test]
fn test_api_message_and_api_error() {
    let err = ApiError::not_found("test::item_not_found", "Item does not exist")
        .with_params(json!({"item_id": 42}));

    assert_eq!(err.status, 404);
    assert_eq!(err.key, "test::item_not_found");
    assert_eq!(err.message, "Item does not exist");

    let resp = err.into_response();
    assert_eq!(resp.status, 404);
    assert_eq!(resp.headers.get("content-type"), Some("application/json"));

    let body: ApiMessage = serde_json::from_slice(&resp.body).expect("deserialize api message");
    assert_eq!(body.key, "test::item_not_found");
    assert_eq!(body.message, "Item does not exist");
    assert_eq!(body.params, json!({"item_id": 42}));
}

#[test]
fn test_router_extractors_and_responses() {
    let mut router = Router::new();

    // 1. GET /items/:id
    router.get("/items/:id", |req: Request| {
        let id = req.param("id").unwrap_or_default();
        if id == "999" {
            return Err(ApiError::not_found("items.not_found", "Item 999 not found"));
        }
        Ok(Response::json(&TestItem {
            id: id.parse().unwrap_or(0),
            name: format!("Item {id}"),
        }))
    });

    // 2. POST /items with Json extractor
    router.post("/items", |Json(payload): Json<CreateReq>| {
        if payload.name.is_empty() {
            return Err(ApiError::unprocessable("validation.name", "Name required"));
        }
        Ok(Response::status_json(
            201,
            &TestItem {
                id: 1,
                name: payload.name,
            },
        ))
    });

    // 3. GET /filter with Query extractor
    router.get(
        "/filter",
        |Query(q): Query<FilterQuery>, Locale(loc): Locale| -> Response {
            Response::json(&json!({
                "category": q.category,
                "locale": loc,
            }))
        },
    );

    let client = TestClient::new(router);

    // Test GET /items/42
    let resp = client.get("/items/42");
    assert_eq!(resp.status, 200);
    let item: TestItem = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(
        item,
        TestItem {
            id: 42,
            name: "Item 42".to_string()
        }
    );

    // Test GET /items/999 (404)
    let resp = client.get("/items/999");
    assert_eq!(resp.status, 404);
    let api_msg: ApiMessage = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(api_msg.key, "items.not_found");

    // Test POST /items (201)
    let resp = client.post_json("/items", &json!({"name": "Test Gadget"}));
    assert_eq!(resp.status, 201);
    let created: TestItem = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(created.name, "Test Gadget");

    // Test POST /items unprocessable (422)
    let resp = client.post_json("/items", &json!({"name": ""}));
    assert_eq!(resp.status, 422);

    // Test Query and Locale
    let mut req = Request::get("/filter?category=electronics");
    req.headers.set("accept-language", "id-ID, id;q=0.9");
    let resp = client.dispatch(req);
    assert_eq!(resp.status, 200);
    let res_json: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(res_json["category"], "electronics");
    assert_eq!(res_json["locale"], "id-ID");

    // Test 405 Method Not Allowed
    let resp = client.post("/items/42", b"".to_vec());
    assert_eq!(resp.status, 405);

    // Test 404 Not Found
    let resp = client.get("/nonexistent/route");
    assert_eq!(resp.status, 404);
}

#[test]
fn test_mcp_and_jobs_and_events() {
    let pkg = Package::new()
        .mcp_tool("reverse", "Reverses input text", |args_json| {
            let val: serde_json::Value =
                serde_json::from_str(args_json).map_err(|e| e.to_string())?;
            let text = val["text"].as_str().unwrap_or_default();
            let reversed: String = text.chars().rev().collect();
            Ok(json!({"reversed": reversed}).to_string())
        })
        .job("daily_sync", |payload| {
            if payload.contains("fail") {
                return Err("Simulated job failure".to_string());
            }
            Ok("{\"synced\":10}".to_string())
        })
        .event("user.signup", |payload| {
            assert!(payload.contains("alice"));
            Ok(())
        })
        .extension("auth", "verify_token", |token| {
            if token.contains("valid") {
                Ok("{\"valid\":true}".to_string())
            } else {
                Err("Invalid token".to_string())
            }
        });

    // 1. MCP Tools
    let tools = pkg.list_mcp_tools();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "reverse");

    let tool_res = pkg.call_mcp_tool("reverse", "{\"text\":\"hello\"}");
    assert!(!tool_res.is_error);
    assert!(tool_res.content.contains("olleh"));

    let unknown_tool = pkg.call_mcp_tool("nonexistent", "{}");
    assert!(unknown_tool.is_error);

    // 2. Jobs
    let job_res = pkg.run_job("daily_sync", "{\"mode\":\"fast\"}");
    assert_eq!(job_res.unwrap(), "{\"synced\":10}");

    let job_fail = pkg.run_job("daily_sync", "{\"mode\":\"fail\"}");
    assert!(job_fail.is_err());

    let job_unknown = pkg.run_job("nonexistent_job", "{}");
    assert!(job_unknown.is_err());

    // 3. Events
    let event_res = pkg.on_event("user.signup", "{\"user\":\"alice\"}");
    assert!(event_res.is_ok());

    // 4. Extensions
    let ext_ok = pkg.call_extension("auth", "verify_token", "{\"token\":\"valid_123\"}");
    assert_eq!(ext_ok.unwrap(), "{\"valid\":true}");

    let ext_err = pkg.call_extension("auth", "verify_token", "{\"token\":\"bad\"}");
    assert!(ext_err.is_err());
}
