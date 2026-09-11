<?php

namespace App\Commerce\Order;

use App\Commerce\Order\Models\OrderRecord;
use RuntimeException;

/**
 * Pencarian record order lokal — dipakai protokol bersama maupun service tiap
 * vertikal. Satu baris per pihak per order (`role` = buyer XOR seller).
 */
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
            throw new RuntimeException("Order {$orderId} (role \"{$expectedRole}\") tak ditemukan di record lokal.");
        }

        return $record;
    }

    /** Vertikal record — baris lama (sebelum kolom `vertical` ada) dibaca sebagai lisensi. */
    public static function verticalOf(OrderRecord $record): OrderVertical
    {
        return OrderVertical::tryFrom((string) $record->vertical) ?? OrderVertical::License;
    }

    public static function stateMachineFor(OrderRecord $record): OrderStateMachine
    {
        return OrderStateMachine::for(self::verticalOf($record));
    }

    /**
     * Endpoint lawan transaksi baris ini.
     *
     * Sebelum M3 nilai ini digali dengan `OrderRequest::fromArray($record->request_json)`
     * — cara yang diam-diam mengasumsikan SEMUA order berbentuk objek vertikal
     * lisensi, dan langsung pecah begitu marketplace punya wire object sendiri.
     * Sekarang ia kolom tersendiri; parsing lama tinggal jadi jalan mundur untuk
     * baris yang dibuat sebelum kolomnya ada.
     */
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
