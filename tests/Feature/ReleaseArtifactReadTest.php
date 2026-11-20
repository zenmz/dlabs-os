<?php

namespace Tests\Feature;

use App\Support\Release\ReleaseArtifact;
use Tests\TestCase;

/**
 * The release artifact reader must take `MANIFEST.json` from the archive WITHOUT loading the archive.
 *
 * This guards the correctness of the read, not the memory bound; the tar is built in PHP because `tar` is not guaranteed on Windows.
 */
class ReleaseArtifactReadTest extends TestCase
{
    public function test_manifest_is_read_from_tar_gz(): void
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

    /** An archive without MANIFEST is rejected naming the file, not via an empty manifest. */
    public function test_archive_without_manifest_is_rejected(): void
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
     * @param  array<string, string>  $berkas  relative to $akar
     * @param  list<array{0: string, 1: string}>  $mentah  full paths, used for long names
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

        // the archive name MUST equal its wrapping folder: ReleaseArtifact derives entry paths from it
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

        // the reader ignores the checksum, but a real tar fills it; an archive real `tar` cannot open would mislead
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
