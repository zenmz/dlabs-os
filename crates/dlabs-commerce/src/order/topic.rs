/// Mailbox labels for the order protocol matching `App\Commerce\Order\OrderTopic`.
pub struct OrderTopic;

impl OrderTopic {
    pub const APP: &str = "dmarket-order";
    pub const MSG_ORDER_REQUEST: &str = "order-request";
    pub const MSG_ORDER_ACCEPTED: &str = "order-accepted";
    pub const MSG_PAYMENT_REPORTED: &str = "payment-reported";
    pub const MSG_ORDER_APPROVED: &str = "order-approved";
    pub const MSG_ORDER_STATUS: &str = "order-status";
}
