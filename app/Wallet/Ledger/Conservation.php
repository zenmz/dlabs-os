<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;

/**
 * Persamaan yang menjaga tidak ada logam yang lahir atau lenyap. Fungsi murni,
 * tanpa I/O dan tanpa state — supaya bisa diuji sebagai property (urutan operasi
 * acak apa pun) di F1, bukan cuma lewat contoh yang kebetulan cocok.
 *
 * Yang dikodekan di sini persis tiga invariant di 05-design-invariants.md:
 * §5 konservasi, §2 rantai reserve, dan definisi saldo tersedia.
 */
final class Conservation
{
    /**
     * Invariant #5: `sum(metal debits) = sum(metal credits)`.
     *
     * Fee DLabs gram-native (role `asset_network_fee`) **tunduk penuh** pada
     * persamaan ini — ia baris credit biasa, bukan mekanisme terpisah. Itulah
     * yang membuat fee tidak pernah bisa jadi celah pencetakan.
     *
     * @param  iterable<FineMg>  $debits
     * @param  iterable<FineMg>  $credits
     */
    public static function metalBalanced(iterable $debits, iterable $credits): bool
    {
        return FineMg::sum($debits)->equals(FineMg::sum($credits));
    }

    /**
     * Invariant #2: `eligible_reserve >= allocated_to_issuers >= total_liability`.
     *
     * `eligible` di sini **sudah mengecualikan** lot ber-`custody_status = bonded`:
     * lot yang menopang `QuorumBond` bukan backing liability holder, dan
     * memasukkannya lalu men-slash-nya jadi saldo korban akan membuat satu lot
     * menopang dua klaim sekaligus.
     */
    public static function reserveChainHolds(FineMg $eligibleReserve, FineMg $allocated, FineMg $totalLiability): bool
    {
        return $eligibleReserve->atLeast($allocated) && $allocated->atLeast($totalLiability);
    }

    /**
     * `total_liability = available + active_locks`. Lock hanya memindah
     * available→locked; ia **tidak menambah** liability (kalau sebaliknya, satu
     * exchange yang menggantung akan terlihat seperti kenaikan kewajiban pool).
     */
    public static function liabilityFromBalances(FineMg $available, FineMg $activeLocks): FineMg
    {
        return $available->plus($activeLocks);
    }

    /**
     * `available = total_credits - total_debits - active_locks`.
     *
     * Melempar kalau hasilnya negatif — itu bukan "saldo minus", melainkan tanda
     * state yang tidak konsisten, dan lebih baik berisik di sini daripada
     * menyebar diam-diam sebagai angka yang salah.
     */
    public static function available(FineMg $totalCredits, FineMg $totalDebits, FineMg $activeLocks): FineMg
    {
        return $totalCredits->minus($totalDebits)->minus($activeLocks);
    }
}
