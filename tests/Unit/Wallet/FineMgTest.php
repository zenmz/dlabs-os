<?php

namespace Tests\Unit\Wallet;

use App\Wallet\Amount\FineMg;
use InvalidArgumentException;
use PHPUnit\Framework\TestCase;

/**
 * `fine_mg` adalah unsigned integer, titik. Kelas ini yang menegakkannya —
 * kriteria "nol float di seluruh jalur nilai" butuh satu gerbang, bukan
 * disiplin tiap penulis kode.
 */
class FineMgTest extends TestCase
{
    public function test_menolak_nilai_negatif(): void
    {
        $this->expectException(InvalidArgumentException::class);

        FineMg::of(-1);
    }

    public function test_from_menolak_float_walau_kebetulan_bulat(): void
    {
        $this->expectExceptionMessage('fine_mg wajib integer');

        FineMg::from(1000.0);
    }

    public function test_from_menolak_string_desimal_dan_string_kosong(): void
    {
        foreach (['1000.5', '1e3', ' 1000', '', 'seribu'] as $bad) {
            try {
                FineMg::from($bad);
                $this->fail("nilai '{$bad}' seharusnya ditolak");
            } catch (InvalidArgumentException) {
                $this->addToAssertionCount(1);
            }
        }
    }

    public function test_from_menerima_string_digit_murni(): void
    {
        $this->assertSame(1_008_500, FineMg::from('1008500')->toInt());
    }

    public function test_from_menolak_string_digit_yang_melewati_batas_64_bit(): void
    {
        // Kalau di-cast diam-diam, nilainya jadi float dan tidak lagi eksak —
        // persis kelas cacat yang membuat saldo "hampir benar".
        $this->expectExceptionMessage('melewati batas integer 64-bit');

        FineMg::from('99999999999999999999');
    }

    public function test_penjumlahan_yang_overflow_ditolak_bukan_dipromosikan_jadi_float(): void
    {
        $besar = FineMg::of(PHP_INT_MAX);

        $this->expectExceptionMessage('melewati batas integer 64-bit');

        $besar->plus(FineMg::of(1));
    }

    public function test_pengurangan_yang_menghasilkan_negatif_ditolak(): void
    {
        $this->expectExceptionMessage('negatif');

        FineMg::of(10)->minus(FineMg::of(11));
    }

    public function test_sum_dan_perbandingan(): void
    {
        $total = FineMg::sum([FineMg::of(1_000_000), FineMg::of(5_000), FineMg::of(3_500)]);

        $this->assertSame(1_008_500, $total->toInt());
        $this->assertTrue($total->greaterThan(FineMg::of(1_008_499)));
        $this->assertTrue($total->atLeast(FineMg::of(1_008_500)));
        $this->assertTrue(FineMg::zero()->isZero());
        $this->assertSame(0, FineMg::sum([])->toInt());
    }

    public function test_json_serialize_menghasilkan_integer_bukan_string_atau_float(): void
    {
        $this->assertSame('1008500', json_encode(FineMg::of(1_008_500)));
    }
}
