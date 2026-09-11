<?php

namespace Tests\Unit\Wallet;

use App\Wallet\Amount\FineMg;
use App\Wallet\Fee\FeeCalculator;
use InvalidArgumentException;
use PHPUnit\Framework\TestCase;

/**
 * Fee wajib **deterministik dari `fine_mg`**: dua verifier mana pun harus dapat
 * angka yang sama dari data ledger + `policy_hash`, tanpa harga spot dan tanpa
 * floating point.
 */
class FeeCalculatorTest extends TestCase
{
    public function test_formula_fixed_mengabaikan_besar_transaksi(): void
    {
        $fee = FeeCalculator::compute(FeeCalculator::FORMULA_FIXED, 3_500, FineMg::of(1_000_000));

        $this->assertSame(3_500, $fee->toInt());
    }

    public function test_basis_points_dihitung_dari_fine_mg_transaksi(): void
    {
        // 35 bps dari 1.000.000 = 3.500
        $fee = FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 35, FineMg::of(1_000_000));

        $this->assertSame(3_500, $fee->toInt());
    }

    public function test_tiga_mode_rounding_atas_sisa_yang_sama(): void
    {
        // 1 bps dari 12.345 = 1,2345 fine_mg
        $amount = FineMg::of(12_345);

        $this->assertSame(1, FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 1, $amount, FeeCalculator::ROUNDING_FLOOR)->toInt());
        $this->assertSame(2, FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 1, $amount, FeeCalculator::ROUNDING_CEIL)->toInt());
        $this->assertSame(1, FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 1, $amount, FeeCalculator::ROUNDING_NEAREST)->toInt());
    }

    public function test_tie_break_nearest_dikunci_round_half_up(): void
    {
        // 1 bps dari 15.000 = 1,5 fine_mg — tepat di tengah.
        // Dokumen tidak menetapkan tie-break; dikunci ke ATAS supaya dua node
        // tak pernah menghitung fee berbeda untuk transaksi yang sama.
        $fee = FeeCalculator::compute(
            FeeCalculator::FORMULA_BASIS_POINTS,
            1,
            FineMg::of(15_000),
            FeeCalculator::ROUNDING_NEAREST,
        );

        $this->assertSame(2, $fee->toInt());
    }

    public function test_ceil_tidak_menaikkan_hasil_yang_sudah_bulat(): void
    {
        $fee = FeeCalculator::compute(
            FeeCalculator::FORMULA_BASIS_POINTS,
            100,
            FineMg::of(1_000_000),
            FeeCalculator::ROUNDING_CEIL,
        );

        $this->assertSame(10_000, $fee->toInt());
    }

    public function test_clamp_min_dan_max(): void
    {
        $min = FineMg::of(500);
        $max = FineMg::of(9_000);

        $kecil = FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 1, FineMg::of(1_000), FeeCalculator::ROUNDING_NEAREST, $min, $max);
        $besar = FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 500, FineMg::of(10_000_000), FeeCalculator::ROUNDING_NEAREST, $min, $max);

        $this->assertSame(500, $kecil->toInt(), 'min_fine_mg tidak diterapkan');
        $this->assertSame(9_000, $besar->toInt(), 'max_fine_mg tidak diterapkan');
    }

    public function test_nilai_besar_tidak_overflow_saat_dikalikan_basis_point(): void
    {
        // amount * bps melewati 64-bit kalau dihitung penuh lebih dulu; hasilnya
        // harus tetap eksak, bukan float yang "kira-kira".
        $amount = FineMg::of(1_000_000_000_000_000_000);

        $fee = FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 35, $amount, FeeCalculator::ROUNDING_FLOOR);

        $this->assertSame(3_500_000_000_000_000, $fee->toInt());
    }

    public function test_policy_tak_koheren_ditolak(): void
    {
        $this->expectExceptionMessage('min_fine_mg melebihi max_fine_mg');

        FeeCalculator::compute(
            FeeCalculator::FORMULA_FIXED,
            100,
            FineMg::of(1_000),
            FeeCalculator::ROUNDING_NEAREST,
            FineMg::of(900),
            FineMg::of(100),
        );
    }

    public function test_formula_dan_rounding_tak_dikenal_ditolak_bukan_jatuh_ke_default(): void
    {
        // Fallback diam-diam ke satu mode berarti dua implementasi bisa berbeda
        // tanpa ada yang mengeluh — persis kegagalan senyap yang dihindari.
        try {
            FeeCalculator::compute('percent_of_spot', 1, FineMg::of(1_000));
            $this->fail('formula tak dikenal seharusnya ditolak');
        } catch (InvalidArgumentException $e) {
            $this->assertStringContainsString('Formula fee tak dikenal', $e->getMessage());
        }

        try {
            FeeCalculator::compute(FeeCalculator::FORMULA_BASIS_POINTS, 1, FineMg::of(12_345), 'bankers');
            $this->fail('rounding tak dikenal seharusnya ditolak');
        } catch (InvalidArgumentException $e) {
            $this->assertStringContainsString('Mode rounding tak dikenal', $e->getMessage());
        }
    }
}
