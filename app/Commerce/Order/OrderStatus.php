<?php

namespace App\Commerce\Order;

enum OrderStatus: string
{
    case Submitted = 'submitted';
    case Accepted = 'accepted';
    case Rejected = 'rejected';
    case Cancelled = 'cancelled';
    case PaymentReported = 'payment_reported';
    // Never set locally; the seller decides expiry and it arrives via an `order-status` notice.
    case Expired = 'expired';
    case Approved = 'approved';
    case PaymentProblem = 'payment_problem';
    case Delivered = 'delivered';

    case Shipped = 'shipped';
    case Received = 'received';
    case Disputed = 'disputed';
}
