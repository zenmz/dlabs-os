#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_commerce::order::{
    MockMailboxTransport, OrderMessenger, OrderStatus, OrderTopic, P2pMailboxTransport,
};
use serde_json::json;

#[test]
fn test_messenger_known_contact_gate() {
    let mock = MockMailboxTransport::new();
    let messenger = OrderMessenger::new(&mock);

    let unknown_ep = "ep-unknown-999";
    let known_ep = "ep-known-123";

    // Attempting to send to unknown endpoint must fail with UnknownContact
    let err = messenger
        .send(
            unknown_ep,
            OrderTopic::MSG_ORDER_REQUEST,
            "ord-001",
            json!({}),
        )
        .unwrap_err();
    assert!(err.to_string().contains("not a known contact"));

    // Add contact and retry
    mock.add_contact(known_ep);
    assert!(mock.is_known_contact(known_ep));

    let res = messenger.send(
        known_ep,
        OrderTopic::MSG_ORDER_REQUEST,
        "ord-001",
        json!({"test": "data"}),
    );
    assert!(res.is_ok());

    let sent = mock.sent_messages.read().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].recipient, known_ep);
    assert_eq!(sent[0].app, OrderTopic::APP);
    assert_eq!(sent[0].msg_type, OrderTopic::MSG_ORDER_REQUEST);
    assert_eq!(sent[0].correlation_id, "ord-001:order-request");
    assert_eq!(sent[0].payload["test"], "data");
}

#[test]
fn test_messenger_send_status_notice() {
    let mock = MockMailboxTransport::new();
    let messenger = OrderMessenger::new(&mock);
    let ep = "ep-partner";
    mock.add_contact(ep);

    let res = messenger.send_status_notice(
        ep,
        "ord-888",
        OrderStatus::PaymentProblem,
        "insufficient_amount",
        1690008888,
    );
    assert!(res.is_ok());

    let sent = mock.sent_messages.read().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].recipient, ep);
    assert_eq!(sent[0].app, OrderTopic::APP);
    assert_eq!(sent[0].msg_type, OrderTopic::MSG_ORDER_STATUS);
    assert_eq!(sent[0].correlation_id, "ord-888:order-status");
    assert_eq!(sent[0].payload["status"], "payment_problem");
    assert_eq!(sent[0].payload["reason_code"], "insufficient_amount");
    assert_eq!(sent[0].payload["at"], 1690008888);
}
