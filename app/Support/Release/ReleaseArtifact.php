<?php

namespace App\Support\Release;

use RuntimeException;
use ZipArchive;

/** One core release artifact on disk, read for signing or verification; only MANIFEST.json is read, by scanning the archive instead of extracting it. */
final class ReleaseArtifact
{
    private ?string $manifestMentah = null;

    public function __construct(public readonly string $path)
    {
        if (! is_file($path)) {
            throw new RuntimeException("Artifact not found: {$path}");
        }
    }

    /** Wrapper folder name inside the archive: the artifact name without extension. */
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
            throw new RuntimeException("MANIFEST.json in {$this->path} is not readable as JSON.");
        }

        return $data;
    }

    /** Detached signature file next to the artifact. */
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
                throw new RuntimeException("Cannot open zip: {$this->path}");
            }

            $isi = $zip->getFromName($entri);
            $zip->close();

            if ($isi === false) {
                throw new RuntimeException("{$entri} is not in {$this->path}.");
            }

            return $this->manifestMentah = $isi;
        }

        $isi = $this->dariTar($entri);

        if ($isi === null) {
            throw new RuntimeException("{$entri} is not in {$this->path}.");
        }

        return $this->manifestMentah = $isi;
    }

    /**
     * Read ONE entry from a tar.gz by scanning headers; PharData would decompress the whole archive into memory (hundreds of MB).
     * Names over 99 chars arrive as a separate GNU longname (`L`) entry, which is handled.
     */
    private function dariTar(string $entri): ?string
    {
        $gz = gzopen($this->path, 'rb');

        if ($gz === false) {
            throw new RuntimeException("Cannot open archive: {$this->path}");
        }

        try {
            $namaPanjang = null;

            while (($header = gzread($gz, 512)) !== false && strlen($header) === 512) {
                // Zero block = end of archive.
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

    /** gzread stops at its own internal boundary, so one call may return a short read. */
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
