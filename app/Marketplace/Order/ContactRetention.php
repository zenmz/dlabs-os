<?php

namespace App\Marketplace\Order;

/**
 * Masa simpan kontak pengiriman (52-marketplace/10-fulfillment-and-disputes.md §3:
 * "jangan simpan selamanya untuk riwayat").
 *
 * 90 hari dihitung dari saat pesanan mencapai ujungnya — cukup panjang untuk
 * sengketa yang baru muncul belakangan (barang lambat, cacat baru ketahuan), cukup
 * pendek untuk bukan arsip. Ini default v1, bukan invariant keamanan.
 */
final class ContactRetention
{
    public const int WINDOW_SECS = 90 * 24 * 60 * 60;

    public static function purgeAfter(int $terminalAt): int
    {
        return $terminalAt + self::WINDOW_SECS;
    }
}
