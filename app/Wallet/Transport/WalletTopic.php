<?php

namespace App\Wallet\Transport;

use App\Support\Canonical;

/**
 * Topic well-known DWallet di atas pipa `feed()` kernel
 * (62-arsitektur-implementasi.md §3).
 *
 * **`feed_id` wajib 32-byte hex** — bukan pilihan gaya, melainkan syarat
 * kernel: `fabric::parse_topic` menolak apa pun yang bukan itu dengan
 * `topic bukan 32-byte hex`. Dokumen arsitektur menuliskan nama topic dalam
 * bentuk yang enak dibaca (`dwallet:pool:{pool_id}:ledger`), dan itu memang
 * bentuk NAMANYA — tapi yang dikirim ke daemon adalah hash-nya, persis pola
 * `LicenseTopic`. Ketahuan saat harness multi-node pertama kali dijalankan;
 * tak ada satu pun test lokal yang bisa menemukannya, karena tak ada satu pun
 * yang memanggil daemon.
 *
 * Nama literalnya tetap disimpan ({@see self::label()}) supaya diagnosis di
 * log daemon tidak berakhir di 64 karakter tanpa arti. Tak ada yang
 * dirahasiakan oleh nama topic: kerahasiaan directory dijaga
 * {@see DirectorySeal}, bukan oleh sulitnya menebak nama.
 */
final class WalletTopic
{
    /** Namespace app di kernel — pemisah antar produk yang berbagi satu daemon. */
    public const string APP = 'dwallet';

    /** Chain block PoolLedger milik sebuah pool. */
    public static function ledgerFeedId(string $poolId): string
    {
        return Canonical::sha256Hex(self::ledgerLabel($poolId));
    }

    /** TrustDirectory pool: membership, binding, status, kunci epoch. */
    public static function directoryFeedId(string $poolId): string
    {
        return Canonical::sha256Hex(self::directoryLabel($poolId));
    }

    /** Store settlement lintas-pool (F8) — dinyatakan di sini supaya pemetaannya satu tempat. */
    public static function settlementFeedId(string $custodyNetworkId): string
    {
        return Canonical::sha256Hex('dwallet:settlement:'.$custodyNetworkId);
    }

    public static function ledgerLabel(string $poolId): string
    {
        return 'dwallet:pool:'.$poolId.':ledger';
    }

    public static function directoryLabel(string $poolId): string
    {
        return 'dwallet:pool:'.$poolId.':directory';
    }

    /**
     * Nama yang bisa dibaca manusia untuk sebuah `feed_id` pool ini, atau null
     * kalau bukan feed DWallet milik pool tersebut.
     *
     * Hash tidak bisa dibalik, jadi ini pencocokan MAJU: dua kandidat dihitung
     * lalu dibandingkan. Itu juga sebabnya pemanggilnya wajib tahu pool mana
     * yang sedang ia tanyakan — node yang ikut banyak pool memang harus
     * menyebutkannya.
     */
    public static function label(string $feedId, string $poolId): ?string
    {
        return match ($feedId) {
            self::ledgerFeedId($poolId) => self::ledgerLabel($poolId),
            self::directoryFeedId($poolId) => self::directoryLabel($poolId),
            default => null,
        };
    }
}
