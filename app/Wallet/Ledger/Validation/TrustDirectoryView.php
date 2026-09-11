<?php

namespace App\Wallet\Ledger\Validation;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;

/**
 * Pandangan read-only atas TrustDirectory pada sebuah titik sequence.
 *
 * Parameter `$atSequence` ada di setiap method dan itu disengaja: status member
 * dan binding **berubah sepanjang waktu**, dan yang menentukan keabsahan sebuah
 * transaksi adalah status pada sequence transaksi itu — bukan status hari ini.
 * Tanpa parameter itu, transaksi lama yang sah akan berhenti sah begitu
 * pemiliknya keluar dari pool, dan itu melanggar invariant #4 ("commit historis
 * tidak menjadi invalid").
 *
 * Implementasi SQLite-nya milik F3; di F1b yang ada baru double in-memory di
 * `tests/`.
 */
interface TrustDirectoryView
{
    public function membershipFor(string $memberId, int $atSequence): ?MembershipCert;

    public function bindingFor(string $bindingRef, int $atSequence): ?WalletBindingCert;

    /** Binding aktif milik sebuah account — dipakai #7 untuk me-resolve penerima. */
    public function bindingForAccount(string $accountId, int $atSequence): ?WalletBindingCert;
}
