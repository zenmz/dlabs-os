#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_commerce::order::{
    MemoryOrderStore, OrderRecord, OrderRecords, OrderStatus, OrderStore, OrderVertical,
};
use dlabs_commerce::routes::{
    CancelOrderPayload, CommerceState, CreateOrderPayload, ReportPaymentPayload, commerce_router,
};
use reqwest::StatusCode;
use serde_json::json;
use std::sync::Arc;
use tokio::net::TcpListener;

#[test]
fn test_memory_order_store_and_records_helpers() {
    let store = MemoryOrderStore::new();

    let record = OrderRecord::new_submitted_buyer(
        "ord-100",
        "ep-seller-1",
        json!({
            "seller_endpoint_id": "ep-seller-1",
            "requested_product_id": "prod-1",
        }),
        1690000000,
    );

    // Save
    let saved = store.save(record).unwrap();
    assert_eq!(saved.id, Some(1));
    assert_eq!(saved.order_id, "ord-100");
    assert_eq!(saved.role, "buyer");

    // Find
    let found = store.find("ord-100", "buyer").unwrap();
    assert_eq!(found.order_id, "ord-100");
    assert_eq!(found.status, "submitted");
    assert_eq!(found.vertical_enum(), OrderVertical::License);

    // Role isolation: not found for seller
    assert!(store.find("ord-100", "seller").is_none());

    // OrderRecords::require
    let req = OrderRecords::require(&store, "ord-100", "buyer").unwrap();
    assert_eq!(req.order_id, "ord-100");

    let err = OrderRecords::require(&store, "ord-nonexistent", "buyer").unwrap_err();
    assert!(err.to_string().contains("not found"));

    // Counterparty fallback
    assert_eq!(OrderRecords::counterparty_of(&found), "ep-seller-1");

    // State machine helper
    let sm = OrderRecords::state_machine_for(&found);
    assert_eq!(sm.vertical, OrderVertical::License);

    // A frame from the counterparty passes; an in-process caller (no sender) too; anything else does not.
    assert!(OrderRecords::sent_by_counterparty(&found, None));
    assert!(OrderRecords::sent_by_counterparty(&found, Some("ep-seller-1")));
    assert!(!OrderRecords::sent_by_counterparty(&found, Some("")));
    assert!(!OrderRecords::sent_by_counterparty(&found, Some("ep-impostor")));

    // Without a stored counterparty the request itself answers, so old rows keep working.
    let mut legacy = found.clone();
    legacy.counterparty_endpoint_id = None;
    assert_eq!(OrderRecords::counterparty_of(&legacy), "ep-seller-1");
    assert!(OrderRecords::sent_by_counterparty(&legacy, Some("ep-seller-1")));
    assert!(!OrderRecords::sent_by_counterparty(&legacy, Some("ep-seller-2")));
}

#[tokio::test]
async fn test_commerce_axum_routes() {
    let store: Arc<dyn OrderStore> = Arc::new(MemoryOrderStore::new());
    let state = CommerceState {
        order_store: store.clone(),
    };

    let app = commerce_router(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let client = reqwest::Client::new();
    let base_url = format!("http://{addr}");

    // 1. GET /orders initially empty
    let resp = client
        .get(format!("{base_url}/orders"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list: Vec<serde_json::Value> = resp.json().await.unwrap();
    assert!(list.is_empty());

    // 2. POST /orders creates new buyer order
    let create_payload = CreateOrderPayload {
        order_id: "ord-200".to_string(),
        seller_endpoint_id: "ep-seller-test".to_string(),
        request_json: json!({
            "seller_endpoint_id": "ep-seller-test",
            "requested_product_id": "prod-xyz",
        }),
    };
    let resp = client
        .post(format!("{base_url}/orders"))
        .json(&create_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let created: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(created["order_id"], "ord-200");
    assert_eq!(created["status"], "submitted");

    // 3. GET /orders now has 1 order
    let resp = client
        .get(format!("{base_url}/orders"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list: Vec<serde_json::Value> = resp.json().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["order_id"], "ord-200");

    // 4. POST /orders/ord-200/report-payment directly from submitted is ILLEGAL (must be accepted first)
    let payment_payload = ReportPaymentPayload {
        transfer_reference: "TRF-123456".to_string(),
        transfer_time_claimed: 1690001234,
        amount_claimed: 75000,
        proof_blob_id: None,
    };
    let resp = client
        .post(format!("{base_url}/orders/ord-200/report-payment"))
        .json(&payment_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Update status to accepted manually in store to simulate seller acceptance
    let mut order = store.find("ord-200", "buyer").unwrap();
    order.status = OrderStatus::Accepted.as_str().to_string();
    store.save(order).unwrap();

    // Now report-payment should succeed
    let resp = client
        .post(format!("{base_url}/orders/ord-200/report-payment"))
        .json(&payment_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let updated: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(updated["status"], "payment_reported");
    assert_eq!(
        updated["payment_reported_json"]["transfer_reference"],
        "TRF-123456"
    );

    // 5. POST /orders/ord-nonexistent/cancel returns 404
    let cancel_payload = CancelOrderPayload {
        reason_code: Some("buyer_regret".to_string()),
    };
    let resp = client
        .post(format!("{base_url}/orders/ord-nonexistent/cancel"))
        .json(&cancel_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // 6. POST /orders/ord-200/cancel from payment_reported is ILLEGAL (cancellation is only from submitted)
    let resp = client
        .post(format!("{base_url}/orders/ord-200/cancel"))
        .json(&cancel_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // 7. Cancel order from submitted status succeeds
    let order_cancel = OrderRecord::new_submitted_buyer(
        "ord-300",
        "ep-seller-cancel",
        json!({}),
        1690000000,
    );
    store.save(order_cancel).unwrap();

    let resp = client
        .post(format!("{base_url}/orders/ord-300/cancel"))
        .json(&cancel_payload)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cancelled: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["reason_code"], "buyer_regret");
}
