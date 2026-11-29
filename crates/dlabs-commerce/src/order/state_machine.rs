use super::status::OrderStatus;
use super::vertical::OrderVertical;
use crate::error::CommerceError;

/// Pure order status transition validator matching `App\Commerce\Order\OrderStateMachine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderStateMachine {
    pub vertical: OrderVertical,
}

impl OrderStateMachine {
    pub fn new(vertical: OrderVertical) -> Self {
        Self { vertical }
    }

    pub fn for_vertical(vertical: OrderVertical) -> Self {
        Self::new(vertical)
    }

    pub fn allows(&self, from: OrderStatus, to: OrderStatus) -> bool {
        // Shared transitions across all verticals
        let shared_match = match from {
            OrderStatus::Submitted => matches!(
                to,
                OrderStatus::Accepted | OrderStatus::Rejected | OrderStatus::Cancelled
            ),
            OrderStatus::Accepted => {
                matches!(to, OrderStatus::PaymentReported | OrderStatus::Expired)
            }
            OrderStatus::PaymentReported => matches!(to, OrderStatus::PaymentProblem),
            OrderStatus::PaymentProblem => matches!(to, OrderStatus::PaymentReported),
            _ => false,
        };

        if shared_match {
            return true;
        }

        // Terminal transitions per vertical
        match self.vertical {
            OrderVertical::License => match from {
                // A free offer (signed price 0) has no accept and no payment, so it goes straight to approved.
                OrderStatus::Submitted => matches!(to, OrderStatus::Approved),
                OrderStatus::PaymentReported => matches!(to, OrderStatus::Approved),
                OrderStatus::Approved => matches!(to, OrderStatus::Delivered),
                _ => false,
            },
            OrderVertical::Marketplace => match from {
                OrderStatus::PaymentReported => matches!(to, OrderStatus::Shipped),
                OrderStatus::Shipped => matches!(to, OrderStatus::Received | OrderStatus::Disputed),
                OrderStatus::Received => matches!(to, OrderStatus::Disputed),
                _ => false,
            },
        }
    }

    pub fn assert_allows(&self, from: OrderStatus, to: OrderStatus) -> Result<(), CommerceError> {
        if !self.allows(from, to) {
            return Err(CommerceError::IllegalTransition {
                vertical: self.vertical.as_str().to_string(),
                from: from.as_str().to_string(),
                to: to.as_str().to_string(),
            });
        }
        Ok(())
    }
}
