#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_commerce::order::{OrderStateMachine, OrderStatus, OrderVertical};

#[test]
fn test_legal_transitions_license() {
    let license = OrderStateMachine::for_vertical(OrderVertical::License);

    let legal = vec![
        (OrderStatus::Submitted, OrderStatus::Accepted),
        (OrderStatus::Submitted, OrderStatus::Rejected),
        (OrderStatus::Submitted, OrderStatus::Cancelled),
        // A free offer skips accept and payment: the signed price of 0 is checked by the caller.
        (OrderStatus::Submitted, OrderStatus::Approved),
        (OrderStatus::Accepted, OrderStatus::PaymentReported),
        (OrderStatus::Accepted, OrderStatus::Expired),
        (OrderStatus::PaymentReported, OrderStatus::Approved),
        (OrderStatus::PaymentReported, OrderStatus::PaymentProblem),
        (OrderStatus::PaymentProblem, OrderStatus::PaymentReported),
        (OrderStatus::Approved, OrderStatus::Delivered),
    ];

    for (from, to) in legal {
        assert!(license.allows(from, to), "Expected {from:?} -> {to:?} to be allowed");
        assert!(license.assert_allows(from, to).is_ok());
    }
}

#[test]
fn test_illegal_transitions_license() {
    let license = OrderStateMachine::for_vertical(OrderVertical::License);

    let illegal = vec![
        (OrderStatus::Submitted, OrderStatus::PaymentReported),
        (OrderStatus::Accepted, OrderStatus::Approved),
        (OrderStatus::Approved, OrderStatus::Approved),
        (OrderStatus::Rejected, OrderStatus::Accepted),
        (OrderStatus::Delivered, OrderStatus::Approved),
        (OrderStatus::Cancelled, OrderStatus::Submitted),
    ];

    for (from, to) in illegal {
        assert!(!license.allows(from, to), "Expected {from:?} -> {to:?} to be disallowed");
        let err = license.assert_allows(from, to).unwrap_err();
        assert!(err.to_string().contains("Illegal order transition"));
    }
}

#[test]
fn test_shared_transitions_in_both_verticals() {
    let shared = vec![
        (OrderStatus::Submitted, OrderStatus::Accepted),
        (OrderStatus::Submitted, OrderStatus::Cancelled),
        (OrderStatus::Accepted, OrderStatus::PaymentReported),
        (OrderStatus::PaymentReported, OrderStatus::PaymentProblem),
    ];

    let license = OrderStateMachine::for_vertical(OrderVertical::License);
    let marketplace = OrderStateMachine::for_vertical(OrderVertical::Marketplace);

    for (from, to) in shared {
        assert!(license.allows(from, to));
        assert!(marketplace.allows(from, to));
    }
}

#[test]
fn test_marketplace_structural_defense_no_path_to_approved() {
    let marketplace = OrderStateMachine::for_vertical(OrderVertical::Marketplace);

    // Structural defense: a physical-goods order cannot trigger license issuance
    assert!(!marketplace.allows(OrderStatus::PaymentReported, OrderStatus::Approved));
    assert!(!marketplace.allows(OrderStatus::Approved, OrderStatus::Delivered));

    let err = marketplace.assert_allows(OrderStatus::PaymentReported, OrderStatus::Approved).unwrap_err();
    assert!(err.to_string().contains("marketplace"));
}

#[test]
fn test_marketplace_shipping_and_dispute_transitions() {
    let marketplace = OrderStateMachine::for_vertical(OrderVertical::Marketplace);

    // Marketplace specific flow
    assert!(marketplace.allows(OrderStatus::PaymentReported, OrderStatus::Shipped));
    assert!(marketplace.allows(OrderStatus::Shipped, OrderStatus::Received));
    assert!(marketplace.allows(OrderStatus::Shipped, OrderStatus::Disputed));
    assert!(marketplace.allows(OrderStatus::Received, OrderStatus::Disputed));

    // License vertical does NOT allow shipping
    let license = OrderStateMachine::for_vertical(OrderVertical::License);
    assert!(!license.allows(OrderStatus::PaymentReported, OrderStatus::Shipped));
}

#[test]
fn a_marketplace_order_has_no_free_approval_and_no_direct_delivery() {
    let market = OrderStateMachine::for_vertical(OrderVertical::Marketplace);
    assert!(!market.allows(OrderStatus::Submitted, OrderStatus::Approved));
    assert!(!market.allows(OrderStatus::Approved, OrderStatus::Delivered));

    let err = market
        .assert_allows(OrderStatus::PaymentReported, OrderStatus::Approved)
        .unwrap_err();
    assert!(err.to_string().contains("marketplace"), "{err}");
}
