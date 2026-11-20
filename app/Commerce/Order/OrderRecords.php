<?php

namespace App\Commerce\Order;

use App\Commerce\Order\Models\OrderRecord;
use RuntimeException;

/** Local order lookup; one row per party per order (`role` = buyer XOR seller). */
final class OrderRecords
{
    public static function find(string $orderId, string $role): ?OrderRecord
    {
        return OrderRecord::query()->where('order_id', $orderId)->where('role', $role)->first();
    }

    public static function require(string $orderId, string $expectedRole): OrderRecord
    {
        $record = self::find($orderId, $expectedRole);
        if ($record === null) {
            throw new RuntimeException("Order {$orderId} (role \"{$expectedRole}\") not found in local records.");
        }

        return $record;
    }

    /** Rows without a `vertical` value are read as license orders. */
    public static function verticalOf(OrderRecord $record): OrderVertical
    {
        return OrderVertical::tryFrom((string) $record->vertical) ?? OrderVertical::License;
    }

    public static function stateMachineFor(OrderRecord $record): OrderStateMachine
    {
        return OrderStateMachine::for(self::verticalOf($record));
    }

    /** Falls back to parsing `request_json` for rows created before the column existed. */
    public static function counterpartyOf(OrderRecord $record): string
    {
        $stored = (string) ($record->counterparty_endpoint_id ?? '');
        if ($stored !== '') {
            return $stored;
        }

        $request = (array) ($record->request_json ?? []);

        return (string) ($record->role === 'buyer'
            ? ($request['seller_endpoint_id'] ?? '')
            : ($request['buyer_reply_address']['endpoint_id'] ?? ''));
    }
}
