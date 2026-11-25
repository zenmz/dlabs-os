use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommerceError {
    #[error("Illegal order transition for vertical {vertical}: {from} -> {to}.")]
    IllegalTransition {
        vertical: String,
        from: String,
        to: String,
    },

    #[error("Order {order_id} (role \"{expected_role}\") not found in local records.")]
    OrderNotFound {
        order_id: String,
        expected_role: String,
    },

    #[error("Recipient {0} is not a known contact; add the contact before sending an order.")]
    UnknownContact(String),

    #[error("Verification failed: {0}")]
    Verification(String),

    #[error("Licensing canonical error: {0}")]
    Canonical(#[from] dlabs_licensing::CanonicalError),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Internal commerce error: {0}")]
    Internal(String),
}
