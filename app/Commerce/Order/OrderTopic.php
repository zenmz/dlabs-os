<?php

namespace App\Commerce\Order;

/**
 * Label mailbox order protocol (Fase 6B, 35-order-protocol.md) — TERPISAH
 * dari `App\Licensing\Store\LicenseTopic::APP` ('dmarket-license', dipakai
 * transport LicenseBundle Fase 4). Satu app, 4 msg_type (satu per wire
 * object state machine).
 */
final class OrderTopic
{
    public const string APP = 'dmarket-order';

    public const string MSG_ORDER_REQUEST = 'order-request';

    public const string MSG_ORDER_ACCEPTED = 'order-accepted';

    public const string MSG_PAYMENT_REPORTED = 'payment-reported';

    public const string MSG_ORDER_APPROVED = 'order-approved';
}
