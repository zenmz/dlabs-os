<?php

namespace App\Commerce\Order\Models;

use Illuminate\Database\Eloquent\Model;

/** Order lokal per-pihak (`dmarket_orders`) — lihat migration utk rasional skema. */
class OrderRecord extends Model
{
    protected $table = 'dmarket_orders';

    protected $fillable = [
        'order_id', 'role', 'vertical', 'status', 'counterparty_endpoint_id', 'seller_cert_id',
        'request_json', 'accepted_json', 'payment_reported_json', 'approved_json',
        'fulfillment_json', 'receipt_issued_at',
        'license_id', 'license_event_hash', 'payment_note', 'reason_code',
    ];

    protected function casts(): array
    {
        return [
            'request_json' => 'array',
            'accepted_json' => 'array',
            'payment_reported_json' => 'array',
            'approved_json' => 'array',
            'fulfillment_json' => 'array',
        ];
    }
}
