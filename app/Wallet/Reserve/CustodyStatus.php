<?php

namespace App\Wallet\Reserve;

/**
 * Status custody satu lot fisik (25-physical-verification.md §ReserveLotAttestation).
 *
 * `bonded` adalah **penegak mekanis** invariant #2, bukan sekadar label
 * informatif: lot yang sedang mengunci `QuorumBond` bukan backing liability
 * holder, dan tanpa nilai enum tersendiri ia tetap terhitung `eligible` lalu
 * ikut dijumlahkan di `ReserveLiabilityCheckpoint` — satu lot menopang dua
 * klaim sekaligus, dan saat di-slash jadi saldo korban, klaim yang satunya
 * kehilangan backing tanpa satu pun angka yang berubah.
 */
enum CustodyStatus: string
{
    case PendingAssay = 'pending_assay';
    case Eligible = 'eligible';
    case Bonded = 'bonded';
    case Quarantined = 'quarantined';
    case InTransfer = 'in_transfer';
    case Redeemed = 'redeemed';
    case LostOrDisputed = 'lost_or_disputed';

    /**
     * Hanya lot `eligible` yang boleh menopang liability holder — `bonded`
     * dikecualikan karena sudah menopang bond.
     */
    public function countsAsEligibleReserve(): bool
    {
        return $this === self::Eligible;
    }

    /**
     * Pemilihan lot oleh custodian saat fulfillment redemption WAJIB memfilter
     * ini. `bonded` setara `quarantined`/`in_transfer` untuk keperluan itu:
     * logamnya ada, tapi ia sedang menjadi jaminan pihak lain
     * (50-redemption.md §Physical redemption holder).
     */
    public function eligibleForRedemption(): bool
    {
        return $this === self::Eligible;
    }
}
