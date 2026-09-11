<?php

namespace App\Licensing\Runtime\Trial;

enum TrialState: string
{
    /** Belum pernah ada trial untuk produk ini (atau produk ini memang tak menawarkan trial). */
    case None = 'none';

    case Active = 'trial';

    case Expired = 'trial-expired';

    /**
     * Jam mundur BUKAN keadaan tersendiri lagi, cuma penanda
     * `TrialEvaluation::$clockSuspicious`. Alasannya di
     * `TrialService::evaluate()`: perhitungan memakai jam tertinggi yang pernah
     * dilihat, jadi memutar jam ke belakang sudah sia-sia dengan sendirinya —
     * sementara menolaknya menciptakan kuncian permanen kalau jam sempat
     * melompat ke depan.
     */

    /** MAC tak cocok: baris disalin dari mesin lain atau diutak-atik — fail-closed. */
    case Tampered = 'trial-tampered';

    /**
     * Identitas mesin tak terbaca, jadi MAC tak bisa diperiksa sama sekali.
     * Sama-sama fail-closed dengan `Tampered`, tapi TIDAK menuduh siapa pun:
     * yang rusak pembacaan mesinnya, bukan datanya.
     */
    case Unverifiable = 'trial-tak-terverifikasi';

    public function allowsAccess(): bool
    {
        return $this === self::Active;
    }
}
