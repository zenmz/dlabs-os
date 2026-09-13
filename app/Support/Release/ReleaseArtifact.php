<?php

namespace App\Support\Release;

use RuntimeException;
use ZipArchive;

/**
 * Satu artefak rilis core di disk, dibaca untuk ditandatangani atau diverifikasi.
 *
 * Satu entri saja yang dibaca — `MANIFEST.json` — dan dibaca dengan MEMINDAI arsipnya,
 * bukan dengan membongkarnya. Membongkar ratusan MB demi satu berkas kecil berarti
 * memasukkan "artefak yang sudah sempat disentuh" ke jalur verifikasi, dan jalur tar-nya
 * juga harus tetap muat di memori (lihat catatan PharData di `dariTar()`).
 */
final class ReleaseArtifact
{
    private ?string $manifestMentah = null;

    public function __construct(public readonly string $path)
    {
        if (! is_file($path)) {
            throw new RuntimeException("Artefak tak ditemukan: {$path}");
        }
    }

    /** Nama folder pembungkus di dalam arsip — sama dengan nama artefak tanpa ekstensi. */
    public function nama(): string
    {
        $base = basename($this->path);

        return str_ends_with($base, '.zip')
            ? substr($base, 0, -4)
            : preg_replace('/\.tar\.(gz|bz2)$/', '', $base) ?? $base;
    }

    public function hash(): string
    {
        return (string) hash_file('sha256', $this->path);
    }

    public function ukuran(): int
    {
        clearstatcache(true, $this->path);

        return (int) filesize($this->path);
    }

    public function manifestHash(): string
    {
        return hash('sha256', $this->manifestMentah());
    }

    /** @return array<string, mixed> */
    public function manifest(): array
    {
        $data = json_decode($this->manifestMentah(), true);

        if (! is_array($data)) {
            throw new RuntimeException("MANIFEST.json di {$this->path} tak terbaca sebagai JSON.");
        }

        return $data;
    }

    /** Berkas tanda tangan detached di samping artefak. */
    public function pathTandaTangan(): string
    {
        return $this->path.'.sig.json';
    }

    private function manifestMentah(): string
    {
        if ($this->manifestMentah !== null) {
            return $this->manifestMentah;
        }

        $entri = $this->nama().'/MANIFEST.json';

        if (str_ends_with($this->path, '.zip')) {
            $zip = new ZipArchive;

            if ($zip->open($this->path) !== true) {
                throw new RuntimeException("Zip tak bisa dibuka: {$this->path}");
            }

            $isi = $zip->getFromName($entri);
            $zip->close();

            if ($isi === false) {
                throw new RuntimeException("{$entri} tak ada di dalam {$this->path}.");
            }

            return $this->manifestMentah = $isi;
        }

        $isi = $this->dariTar($entri);

        if ($isi === null) {
            throw new RuntimeException("{$entri} tak ada di dalam {$this->path}.");
        }

        return $this->manifestMentah = $isi;
    }

    /**
     * Ambil SATU entri dari tar.gz dengan memindai headernya, bukan dengan membongkar arsip.
     *
     * TIDAK memakai `PharData`: ia mendekompresi seluruh arsip ke memori lebih dulu, dan
     * artefak rilis berukuran ratusan MB — `core:bundle-verify` mati dengan "Allowed memory
     * size exhausted" pada artefak sungguhan, sementara seluruh uji unitnya hijau karena tak
     * satu pun menyentuh arsip nyata.
     *
     * Format tar: header 512 byte (nama di offset 0, ukuran oktal di 124), lalu isinya
     * dibulatkan ke kelipatan 512. Nama >99 karakter dibawa entri terpisah bertipe `L`
     * (GNU longname) — ditangani, karena nama folder artefak + path panjang melewatinya.
     */
    private function dariTar(string $entri): ?string
    {
        $gz = gzopen($this->path, 'rb');

        if ($gz === false) {
            throw new RuntimeException("Arsip tak bisa dibuka: {$this->path}");
        }

        try {
            $namaPanjang = null;

            while (($header = gzread($gz, 512)) !== false && strlen($header) === 512) {
                // Blok nol = akhir arsip.
                if (trim($header, "\0") === '') {
                    return null;
                }

                $nama = $namaPanjang ?? rtrim(substr($header, 0, 100), "\0");
                $namaPanjang = null;
                $ukuran = (int) octdec(trim(substr($header, 124, 12), "\0 ") ?: '0');
                $blok = (int) ceil($ukuran / 512) * 512;
                $tipe = $header[156];

                if ($tipe === 'L') {
                    $namaPanjang = rtrim($this->bacaTepat($gz, $ukuran, $blok), "\0");

                    continue;
                }

                if ($nama === $entri) {
                    return substr($this->bacaTepat($gz, $ukuran, $blok), 0, $ukuran);
                }

                if ($blok > 0) {
                    gzseek($gz, $blok, SEEK_CUR);
                }
            }
        } finally {
            gzclose($gz);
        }

        return null;
    }

    /** gzread berhenti di batas internalnya sendiri, jadi satu panggilan tak dijamin utuh. */
    private function bacaTepat($gz, int $ukuran, int $blok): string
    {
        $isi = '';

        while (strlen($isi) < $blok) {
            $potong = gzread($gz, $blok - strlen($isi));

            if ($potong === false || $potong === '') {
                break;
            }

            $isi .= $potong;
        }

        return $isi;
    }
}
