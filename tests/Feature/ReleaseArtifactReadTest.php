<?php

namespace Tests\Feature;

use App\Support\Release\ReleaseArtifact;
use Tests\TestCase;

/**
 * Pembaca artefak rilis harus mengambil `MANIFEST.json` dari arsip TANPA memuat arsipnya.
 *
 * Ini lahir dari cacat nyata: versi pertama memakai `PharData`, yang mendekompresi seluruh
 * tar.gz lebih dulu, dan `core:bundle-verify` mati dengan "Allowed memory size exhausted"
 * pada artefak 300 MB pertama yang dicobanya.
 *
 * BATAS YANG DIAKUI: uji di sini menjaga PEMBACAANNYA benar, BUKAN batas memorinya. Penjaga
 * memori sudah dicoba dan dibuang — pada arsip sebesar apa pun yang masih pantas ada di
 * suite, `PharData` tetap lolos, jadi uji itu hijau atas kode yang justru cacat. Yang
 * menangkap kelas ini cuma menjalankan `core:bundle-verify` terhadap artefak sungguhan.
 *
 * Tar dirakit di PHP, bukan dengan memanggil `tar`: `CrossOsConventionTest` menjaga inti
 * tetap jalan di Windows, dan perkakas itu tak dijamin ada di sana.
 */
class ReleaseArtifactReadTest extends TestCase
{
    public function test_manifest_dibaca_dari_tar_gz(): void
    {
        $isi = '{"versi":"1.2.3","os":"linux","arch":"amd64"}';
        $path = $this->tarGz('dlabsos-core-1.2.3-linux-amd64', [
            'padding.bin' => str_repeat('x', 4096),
            'MANIFEST.json' => $isi,
        ]);

        try {
            $artefak = new ReleaseArtifact($path);

            $this->assertSame('1.2.3', $artefak->manifest()['versi']);
            $this->assertSame(hash('sha256', $isi), $artefak->manifestHash());
        } finally {
            unlink($path);
        }
    }

    /** Arsip tanpa MANIFEST harus ditolak dengan sebutan berkasnya, bukan lewat manifest kosong. */
    public function test_arsip_tanpa_manifest_ditolak(): void
    {
        $path = $this->tarGz('dlabsos-core-1.2.3-linux-amd64', ['lain.txt' => 'halo']);

        try {
            $this->expectExceptionMessageMatches('/MANIFEST\.json is not in/');
            (new ReleaseArtifact($path))->manifest();
        } finally {
            unlink($path);
        }
    }

    /**
     * @param  array<string, string>  $berkas  relatif terhadap $akar
     * @param  list<array{0: string, 1: string}>  $mentah  path penuh, dipakai untuk nama panjang
     */
    private function tarGz(string $akar, array $berkas, array $mentah = []): string
    {
        $tar = '';

        foreach ($berkas as $nama => $isi) {
            $mentah[] = [$akar.'/'.$nama, $isi];
        }

        foreach ($mentah as [$nama, $isi]) {
            if (strlen($nama) > 99) {
                $tar .= $this->headerTar('././@LongLink', strlen($nama) + 1, 'L');
                $tar .= $this->blok($nama."\0");
            }

            $tar .= $this->headerTar(substr($nama, 0, 100), strlen($isi), '0');
            $tar .= $this->blok($isi);
        }

        $tar .= str_repeat("\0", 1024);

        // Nama arsip HARUS sama dengan folder pembungkusnya: itulah cara ReleaseArtifact
        // menurunkan path entri, dan artefak nyata memang dirakit begitu.
        $path = sys_get_temp_dir().'/'.$akar.'.tar.gz';
        file_put_contents($path, (string) gzencode($tar));

        return $path;
    }

    private function headerTar(string $nama, int $ukuran, string $tipe): string
    {
        $h = str_pad($nama, 100, "\0");
        $h .= str_pad('0000644', 8, "\0");          // mode
        $h .= str_pad('0000000', 8, "\0").str_pad('0000000', 8, "\0"); // uid, gid
        $h .= str_pad(sprintf('%011o', $ukuran), 12, "\0");
        $h .= str_pad(sprintf('%011o', 0), 12, "\0"); // mtime
        $h .= str_repeat(' ', 8);                     // checksum, diisi di bawah
        $h .= $tipe;
        $h = str_pad($h, 512, "\0");

        // Checksum tak dibaca pembacanya, tapi tar yang benar mengisinya — arsip uji yang
        // tak bisa dibuka `tar` sungguhan akan menyesatkan siapa pun yang memeriksanya.
        $jumlah = 0;
        for ($i = 0; $i < 512; $i++) {
            $jumlah += ord($h[$i]);
        }

        return substr_replace($h, str_pad(sprintf('%06o', $jumlah), 7, "\0").' ', 148, 8);
    }

    private function blok(string $isi): string
    {
        return str_pad($isi, (int) ceil(strlen($isi) / 512) * 512, "\0");
    }
}
