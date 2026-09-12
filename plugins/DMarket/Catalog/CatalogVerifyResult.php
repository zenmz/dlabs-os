<?php

namespace App\Plugins\DMarket\Catalog;

/**
 * Hasil pure `CatalogVerifier` — TERPISAH dari `App\Licensing\Store\IngestResult`
 * (itu keyed by event_hash forest license/governance; ini generik utk
 * ProductDefinition/VendorOffer). `missingRefs` non-null berarti verifikasi
 * berhenti karena butuh objek lain yang BELUM tiba (cert/root-policy) —
 * caller (CatalogIngestPipeline) memetakan ini jadi quarantine, BUKAN
 * ditolak permanen (35-order-protocol.md/32-market-catalog... §quarantine).
 */
final readonly class CatalogVerifyResult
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
