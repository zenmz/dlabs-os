<?php

namespace App\Wallet;

use App\Support\Canonical;

/**
 * `settlement_id` **wajib content-addressed**, bukan string bebas pilih
 * sender/issuer (45-cross-pool-exchange.md §PoolExchangeContract).
 *
 * Alasannya bukan kerapian: dengan ID bebas pilih, pihak jahat dapat sengaja
 * menebak/menyalin `settlement_id` milik exchange lain untuk memicu kondisi
 * "duplicate id, payload beda" — yang menurut 47-pool-exchange-store.md
 * berstatus conflict/incident dan berujung suspension settlement key
 * **network-wide**. Begitu ID adalah fungsi dari isinya, kondisi itu nyaris
 * mustahil kecuali memang ada equivocation asli.
 */
final class SettlementId
{
    public static function derive(
        string $fromIssuerId,
        string $toIssuerId,
        string $senderAccountId,
        string $recipientAccountId,
        string $sourceLockTxRef,
        int $createdAt,
        string $quoteId,
    ): string {
        return Canonical::sha256Hex(Canonical::signingBytes(
            DomainSeparation::TAG,
            DomainSeparation::OBJECT_SETTLEMENT_COMMIT,
            [
                'from_issuer_id' => $fromIssuerId,
                'to_issuer_id' => $toIssuerId,
                'sender_account_id' => $senderAccountId,
                'recipient_account_id' => $recipientAccountId,
                'source_lock_tx_ref' => $sourceLockTxRef,
                'created_at' => $createdAt,
                'quote_id' => $quoteId,
            ]
        ));
    }
}
