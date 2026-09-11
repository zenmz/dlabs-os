<?php

namespace App\Wallet\Ledger;

/**
 * Kosakata Action v1 (30-asset-chain-schema.md §Action v1) sebagai enum
 * **tertutup**.
 *
 * Kenapa enum, bukan string: action yang tak dikenal di jalur state machine
 * adalah kelas cacat termahal di ledger. Ia tidak melempar apa pun — efeknya
 * cuma nol — sementara block-nya terlanjur diterima dan di-append. Dua node
 * yang berbeda versi lalu punya saldo berbeda untuk chain yang identik, tanpa
 * satu pun error di mana pun. Dengan enum, string asing gagal di gerbang
 * masuk; dengan `match` tanpa `default`, action baru yang lupa ditangani gagal
 * saat build, bukan saat produksi.
 */
enum Action: string
{
    case AccountOpen = 'account_open';
    case Mint = 'mint';
    case Transfer = 'transfer';
    case ExchangeLock = 'exchange_lock';
    case ExchangeUnlock = 'exchange_unlock';
    case RedemptionLock = 'redemption_lock';
    case RedemptionUnlock = 'redemption_unlock';
    case RedemptionCommit = 'redemption_commit';
    case KeyRotate = 'key_rotate';
    case AccountFreeze = 'account_freeze';
    case AccountUnfreeze = 'account_unfreeze';
    case RecoveryAdjustment = 'recovery_adjustment';
    case BondLock = 'bond_lock';
    case BondRelease = 'bond_release';
    case BondSlash = 'bond_slash';

    /**
     * Action yang semantik state-nya belum ditegakkan di F1a. Bukan "belum
     * sempat": ketiganya bergantung pada objek yang memang belum ada —
     * `recovery_adjustment` pada `SuccessionDirective` + penjaga validasi #18,
     * `bond_*` pada `QuorumBond`/`ReserveLotAttestation` + #15/#16/#19. Yang
     * ditegakkan sekarang adalah bahwa mereka **ditolak terang-terangan**
     * ({@see UnsupportedAction}), bukan lewat begitu saja tanpa efek.
     */
    public function isSupportedInLedgerFold(): bool
    {
        return match ($this) {
            self::RecoveryAdjustment, self::BondLock, self::BondRelease, self::BondSlash => false,
            default => true,
        };
    }

    /**
     * Apakah otorisasi action ini berbentuk `TransactionIntent`.
     *
     * **Ditemukan saat replikasi dibuat nyata (F3).** Empat action siklus hidup
     * tidak pernah punya intent, dan tak mungkin punya: `account_open`
     * diotorisasi `WalletRegistrationRequest` (account-nya belum ada, jadi belum
     * ada spend key terdaftar yang bisa menandatangani intent), `key_rotate`
     * oleh signature master key, `account_freeze`/`account_unfreeze` oleh
     * `HolderFreezeRequest`. Sampai F1b hal itu tak terlihat karena test
     * menyuntikkan intent untuk SETIAP transaksi; begitu ada node kedua yang
     * memverifikasi block sungguhan, tak satu pun block registrasi bisa
     * diterima — aturan #5 dan #8 menuntut intent yang menurut desainnya memang
     * tak ada.
     *
     * Konsekuensi yang harus diakui, bukan disembunyikan: untuk keempat action
     * ini replika hari ini bersandar pada **signature issuer** saja. Objek
     * otorisasi aslinya (`WalletRegistrationRequest`, `HolderFreezeRequest`)
     * belum direplikasi, jadi belum ada yang bisa diperiksa ulang. Yang tetap
     * ditegakkan: keempatnya WAJIB tidak membawa debit — kalau boleh, ia jadi
     * pintu memindahkan nilai tanpa otorisasi holder sama sekali.
     */
    public function authorizedByIntent(): bool
    {
        return match ($this) {
            self::AccountOpen, self::KeyRotate, self::AccountFreeze, self::AccountUnfreeze => false,
            default => true,
        };
    }

    /** Action yang memindahkan saldo dari `available` ke `locked` tanpa menambah liability. */
    public function isLock(): bool
    {
        return $this === self::ExchangeLock || $this === self::RedemptionLock;
    }
}
