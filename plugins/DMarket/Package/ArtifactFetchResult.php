<?php

namespace App\Plugins\DMarket\Package;

/**
 * Hasil `ArtifactFetcher::fetch()`. `path` hanya terisi kalau byte SUDAH lolos
 * `ArtifactVerifier` — tak ada jalur yang mengembalikan path byte belum
 * terverifikasi, supaya pemanggil tak bisa "kelupaan" memverifikasi.
 */
final readonly class ArtifactFetchResult
{
    /**
     * @param  string[]  $attempts  catatan per sumber yang dicoba (untuk pesan operator)
     */
    private function __construct(
        public bool $ok,
        public ?string $path = null,
        public ?string $source = null,
        public ?string $reason = null,
        public array $attempts = [],
        // Ada sumber yang GAGAL DIHUBUNGI (bukan "tak punya byte", bukan "byte
        // ditolak verifikasi"). Dipisah supaya pemanggil bisa membedakan kegagalan
        // yang layak diulang nanti dari kegagalan yang mengulanginya pun percuma —
        // tanpa ini pemanggil terpaksa mencocokkan teks `attempts`, dan penilaian
        // sepenting itu tak boleh bergantung pada kalimat yang bisa diedit.
        public bool $unreachable = false,
    ) {}

    /** @param string[] $attempts */
    public static function verified(string $path, string $source, array $attempts = []): self
    {
        return new self(true, $path, $source, null, $attempts);
    }

    /** @param string[] $attempts */
    public static function failed(string $reason, array $attempts = [], bool $unreachable = false): self
    {
        return new self(false, null, null, $reason, $attempts, $unreachable);
    }
}
