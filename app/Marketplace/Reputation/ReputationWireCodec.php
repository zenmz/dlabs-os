<?php

namespace App\Marketplace\Reputation;

use Throwable;

/**
 * Amplop wire `TradeReceipt`. Memakai amplop ber-`kind` yang **sama** dengan listing
 * — `ListingWireCodec` sejak M1 memang dirancang begitu justru untuk objek ini, jadi
 * feed per-penjual tak perlu topic kedua.
 */
final class ReputationWireCodec
{
    public const string KIND_TRADE_RECEIPT = 'trade-receipt';

    public static function encode(TradeReceipt $receipt): array
    {
        return ['kind' => self::KIND_TRADE_RECEIPT, 'receipt' => $receipt->toArray()];
    }

    public static function decode(array $envelope): ?TradeReceipt
    {
        if (($envelope['kind'] ?? null) !== self::KIND_TRADE_RECEIPT || ! is_array($envelope['receipt'] ?? null)) {
            return null;
        }

        try {
            return TradeReceipt::fromArray($envelope['receipt']);
        } catch (Throwable) {
            return null;
        }
    }
}
