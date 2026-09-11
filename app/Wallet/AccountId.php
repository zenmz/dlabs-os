<?php

namespace App\Wallet;

use App\Support\Canonical;

/**
 * `account_id = sha256("dlabsos-dwallet-account-v1" || wallet_master_pubkey)`
 * (12-wallet-creation.md §Pembentukan identifier).
 *
 * Prefix domain wajib supaya hash key DWallet tak dapat disalahartikan sebagai
 * identifier protokol lain. Relasi ini **invariant yang dicek selamanya**, bukan
 * cuma saat pembuatan — tidak ada jalur (rotasi key, recovery, warisan) yang
 * membuat sebuah `account_id` menunjuk master pubkey berbeda. Itulah alasan
 * pewarisan memakai akun baru milik ahli waris + pindah saldo, bukan mengoper
 * akun almarhum (55-governance-recovery-operations.md §Member meninggal).
 *
 * Karena itu {@see self::matches()} ada sebagai satu fungsi yang bisa dipanggil
 * di mana pun cek itu diperlukan — kalau tiap pemanggil menulis hash-nya sendiri,
 * cepat atau lambat salah satu dari mereka melonggarkannya.
 */
final class AccountId
{
    public static function derive(string $walletMasterPubkeyHex): string
    {
        return Canonical::sha256Hex(
            DomainSeparation::ACCOUNT_ID_TAG.Canonical::hexDecode($walletMasterPubkeyHex)
        );
    }

    public static function matches(string $accountId, string $walletMasterPubkeyHex): bool
    {
        return hash_equals(self::derive($walletMasterPubkeyHex), $accountId);
    }
}
