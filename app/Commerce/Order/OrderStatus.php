<?php

namespace App\Commerce\Order;

/** State machine order (35-order-protocol.md, diagram mermaid). */
enum OrderStatus: string
{
    case Submitted = 'submitted';
    case Accepted = 'accepted';
    case Rejected = 'rejected';
    case Cancelled = 'cancelled';
    case PaymentReported = 'payment_reported';
    /**
     * TIDAK ada transisi lokal yang menghasilkannya — node ini tak pernah
     * mengedaluwarsakan ordernya sendiri, dan itu disengaja: menambah cron
     * auto-expire di desktop single-user berarti order bisa mati saat mesinnya
     * kebetulan menyala, dan tak mati saat kebetulan tidur. Yang menentukan
     * order hangus adalah PENJUAL, dan keputusannya sampai ke sini lewat notice
     * `order-status` (OrderService::ingestStatusNotice) — jadi nilai ini
     * terpakai, cuma tak pernah berasal dari sini.
     */
    case Expired = 'expired';
    case Approved = 'approved';
    case PaymentProblem = 'payment_problem';
    case Delivered = 'delivered';

    // Ujung vertikal marketplace (M3, 52-marketplace/10-fulfillment-and-disputes.md).
    case Shipped = 'shipped';
    case Received = 'received';
    case Disputed = 'disputed';
}
