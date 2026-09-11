<?php

namespace App\Wallet\Fee;

use App\Wallet\Amount\FineMg;
use InvalidArgumentException;

/**
 * Perhitungan fee DLabs — **sepenuhnya deterministik dari `fine_mg`**
 * (40-network-and-issuer-fees.md §DlabsFeePolicy).
 *
 * Harga spot tidak pernah masuk ke sini. Draf awal sempat memakai
 * `basis_points_of_spot_estimate` dan itu ditinggalkan justru karena membuat
 * nominal fee bergantung sumber non-deterministik yang boleh basi/berbeda antar
 * klien: dua verifier harus selalu mendapat angka yang sama dari data ledger +
 * `policy_hash` saja, tanpa perlu tahu harga emas hari itu.
 *
 * Aritmetikanya integer murni — tidak ada satu pun operasi floating point,
 * termasuk untuk pembulatan. `amount * bps` bisa melewati 64-bit untuk nilai
 * besar, jadi pembagiannya dipecah (hasil-bagi + sisa) alih-alih dihitung penuh
 * lebih dulu; sisa itu sekaligus yang menentukan pembulatan secara eksak.
 */
final class FeeCalculator
{
    public const string FORMULA_FIXED = 'fixed_fine_mg';

    public const string FORMULA_BASIS_POINTS = 'basis_points_of_amount';

    public const string ROUNDING_CEIL = 'fine_mg_ceil';

    public const string ROUNDING_FLOOR = 'fine_mg_floor';

    public const string ROUNDING_NEAREST = 'fine_mg_nearest';

    private const int BPS_DIVISOR = 10_000;

    /**
     * @param  self::FORMULA_*  $formula
     * @param  int  $value  fee tetap (fine_mg) untuk FORMULA_FIXED, atau basis
     *                      point untuk FORMULA_BASIS_POINTS
     * @param  self::ROUNDING_*  $rounding
     */
    public static function compute(
        string $formula,
        int $value,
        FineMg $amount,
        string $rounding = self::ROUNDING_NEAREST,
        ?FineMg $minFee = null,
        ?FineMg $maxFee = null,
    ): FineMg {
        if ($value < 0) {
            throw new InvalidArgumentException("Nilai policy fee tidak boleh negatif: {$value}");
        }

        if ($minFee !== null && $maxFee !== null && $minFee->greaterThan($maxFee)) {
            throw new InvalidArgumentException('min_fine_mg melebihi max_fine_mg — policy fee tidak koheren.');
        }

        $fee = match ($formula) {
            self::FORMULA_FIXED => FineMg::of($value),
            self::FORMULA_BASIS_POINTS => self::basisPoints($amount, $value, $rounding),
            default => throw new InvalidArgumentException("Formula fee tak dikenal: {$formula}"),
        };

        return self::clamp($fee, $minFee, $maxFee);
    }

    /**
     * `fee = amount * bps / 10000`, dibulatkan sesuai `rounding`.
     *
     * Tie-break `fine_mg_nearest` dikunci **round-half-up** (tepat setengah
     * dibulatkan ke atas). Dokumen tidak menetapkannya, dan "terserah
     * implementasi" bukan pilihan yang sah di sini: dua node yang memilih
     * tie-break berbeda akan menghitung fee berbeda untuk transaksi yang sama,
     * lalu saling menolak block-nya. Keputusan ini dicatat di
     * docs/ADR.md ADR-442.
     */
    private static function basisPoints(FineMg $amount, int $bps, string $rounding): FineMg
    {
        $amountValue = $amount->toInt();

        $whole = intdiv($amountValue, self::BPS_DIVISOR) * $bps;

        if (! is_int($whole)) {
            throw new InvalidArgumentException('Perhitungan fee melewati batas integer 64-bit.');
        }

        $partial = ($amountValue % self::BPS_DIVISOR) * $bps;
        $floor = $whole + intdiv($partial, self::BPS_DIVISOR);
        $remainder = $partial % self::BPS_DIVISOR;

        if (! is_int($floor)) {
            throw new InvalidArgumentException('Perhitungan fee melewati batas integer 64-bit.');
        }

        return FineMg::of(match ($rounding) {
            self::ROUNDING_FLOOR => $floor,
            self::ROUNDING_CEIL => $remainder > 0 ? $floor + 1 : $floor,
            self::ROUNDING_NEAREST => $remainder * 2 >= self::BPS_DIVISOR ? $floor + 1 : $floor,
            default => throw new InvalidArgumentException("Mode rounding tak dikenal: {$rounding}"),
        });
    }

    private static function clamp(FineMg $fee, ?FineMg $minFee, ?FineMg $maxFee): FineMg
    {
        if ($minFee !== null && $minFee->greaterThan($fee)) {
            $fee = $minFee;
        }

        if ($maxFee !== null && $fee->greaterThan($maxFee)) {
            $fee = $maxFee;
        }

        return $fee;
    }
}
