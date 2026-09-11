<?php

namespace Tests\Unit\Wallet;

use PHPUnit\Framework\TestCase;

/**
 * Penjaga struktural: **nol floating point di jalur nilai `app/Wallet/`**
 * (05-design-invariants.md §6).
 *
 * Kenapa penjaga struktural, bukan cukup unit test: unit test membuktikan kode
 * yang ADA hari ini benar. Yang perlu dijaga di sini adalah kode yang belum
 * ditulis — satu `round()` yang disisipkan enam bulan lagi karena "lebih
 * gampang" akan lolos semua test lain dan cuma menyebabkan selisih satu mg yang
 * muncul di rekonsiliasi, jauh dari tempat ia ditulis.
 */
class NoFloatGuardTest extends TestCase
{
    private const array TERLARANG = [
        '/\bfloat\b/' => 'tipe float',
        '/\(float\)/' => 'cast (float)',
        '/\(double\)/' => 'cast (double)',
        '/\bround\s*\(/' => 'round()',
        '/\bfloor\s*\(/' => 'floor()',
        '/\bceil\s*\(/' => 'ceil()',
        '/\bnumber_format\s*\(/' => 'number_format()',
        '/\bfdiv\s*\(/' => 'fdiv()',
        '/\bbcdiv\s*\(/' => 'bcdiv()',
    ];

    public function test_tak_ada_floating_point_di_app_wallet(): void
    {
        $temuan = [];

        foreach ($this->berkasWallet() as $path) {
            foreach ($this->barisKode($path) as $nomor => $baris) {
                foreach (self::TERLARANG as $pola => $label) {
                    if (preg_match($pola, $baris)) {
                        $relatif = str_replace(dirname(__DIR__, 3).'/', '', $path);
                        $temuan[] = "{$relatif}:{$nomor} — {$label}: ".trim($baris);
                    }
                }
            }
        }

        $this->assertSame(
            [],
            $temuan,
            "Jalur nilai DWallet wajib integer murni. Temuan:\n".implode("\n", $temuan)
        );
    }

    public function test_penjaga_ini_benar_benar_bisa_merah(): void
    {
        // Tanpa ini, penjaga di atas bisa saja tak pernah cocok apa pun (mis.
        // polanya salah tulis) dan tetap hijau selamanya.
        $contoh = '        $fee = round($amount * 0.0035);';
        $cocok = false;

        foreach (array_keys(self::TERLARANG) as $pola) {
            if (preg_match($pola, $contoh)) {
                $cocok = true;
                break;
            }
        }

        $this->assertTrue($cocok, 'pola penjaga tidak mengenali kode float yang jelas-jelas terlarang');
    }

    /** @return list<string> */
    private function berkasWallet(): array
    {
        $dir = dirname(__DIR__, 3).'/app/Wallet';
        $iterator = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($dir));
        $files = [];

        foreach ($iterator as $file) {
            if ($file->isFile() && $file->getExtension() === 'php') {
                $files[] = $file->getPathname();
            }
        }

        sort($files);

        $this->assertNotEmpty($files, 'tak ada berkas PHP di app/Wallet — penjaga jadi tak bermakna');

        return $files;
    }

    /**
     * Komentar & docblock dikecualikan: dokumen di dalam kode memang menyebut
     * kata "float" untuk menjelaskan kenapa ia dilarang, dan itu bukan
     * pelanggaran.
     *
     * @return array<int, string>
     */
    private function barisKode(string $path): array
    {
        $hasil = [];
        $dalamBlok = false;

        foreach (file($path) as $i => $baris) {
            $trim = ltrim($baris);

            if ($dalamBlok) {
                if (str_contains($trim, '*/')) {
                    $dalamBlok = false;
                }

                continue;
            }

            if (str_starts_with($trim, '/*')) {
                $dalamBlok = ! str_contains($trim, '*/');

                continue;
            }

            if ($trim === '' || str_starts_with($trim, '//') || str_starts_with($trim, '*')) {
                continue;
            }

            // Buang komentar ekor supaya penjelasan di ujung baris tak terhitung.
            $kode = preg_replace('#//.*$#', '', $baris);

            $hasil[$i + 1] = $kode;
        }

        return $hasil;
    }
}
