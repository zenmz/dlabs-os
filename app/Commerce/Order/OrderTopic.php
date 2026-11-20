<?php

namespace App\Commerce\Order;

/** Mailbox labels for the order protocol; separate from `LicenseTopic::APP`. */
final class OrderTopic
{
    public const string APP = 'dmarket-order';

    public const string MSG_ORDER_REQUEST = 'order-request';

    public const string MSG_ORDER_ACCEPTED = 'order-accepted';

    public const string MSG_PAYMENT_REPORTED = 'payment-reported';

    public const string MSG_ORDER_APPROVED = 'order-approved';
}
