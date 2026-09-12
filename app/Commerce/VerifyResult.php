<?php

namespace App\Commerce;

/**
 * Hasil verifikasi objek commerce — pure, tak melempar: verifier mengembalikan
 * keputusan, pemanggil yang memutuskan mau di-persist, di-quarantine, atau dibuang.
 *
 * `missingRefs` non-null berarti verifikasi berhenti karena menunggu objek lain
 * yang belum tiba (mis. cert). Vertikal marketplace praktis tak memakainya —
 * listing self-signed tak menunggu apa pun — tapi bentuknya dipertahankan supaya
 * satu tipe hasil bisa melayani kedua vertikal.
 *
 * Kembaran `App\Plugins\DMarket\Catalog\CatalogVerifyResult` SENGAJA dibiarkan hidup
 * sendiri: memindahkan jalur lisensi yang sudah berjalan ke tipe ini hanya demi
 * kerapian bukan tukar yang sepadan. Kalau suatu saat ia disentuh untuk alasan
 * lain, di situlah waktunya disatukan.
 */
final readonly class VerifyResult
{
    private function __construct(
        public bool $valid,
        public ?string $reason = null,
        public ?array $missingRefs = null,
    ) {}

    public static function ok(): self
    {
        return new self(true);
    }

    public static function invalid(string $reason): self
    {
        return new self(false, $reason);
    }

    /** @param  string[]  $refs */
    public static function missing(array $refs, string $reason): self
    {
        return new self(false, $reason, $refs);
    }

    public function isMissing(): bool
    {
        return $this->missingRefs !== null;
    }
}
