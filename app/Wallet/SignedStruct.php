<?php

namespace App\Wallet;

use App\Support\Canonical;

/**
 * Kontrak dasar semua struct signed di `app/Wallet`. Subclass menyediakan
 * `objectType()` dan `payload()` (field yang ikut di-hash/ditandatangani, TANPA
 * field signature-nya sendiri) — dari situ `signingBytes()`/`contentHash()`
 * konsisten di semua tempat (05-design-invariants.md §6).
 *
 * Ini kelas tersendiri, **bukan** turunan `App\Licensing\SignedStruct`, justru
 * karena tag domainnya berbeda: yang membedakan objek DWallet dari objek DMarket
 * adalah TAG yang ikut ditandatangani, jadi menyatukan base class-nya akan
 * menghapus pemisahan yang sengaja dibuat.
 */
abstract readonly class SignedStruct
{
    abstract public function objectType(): string;

    /** @return array<string, mixed> field signed, TANPA `signature`/`*_signatures`. */
    abstract public function payload(): array;

    public function contentHash(): string
    {
        return Canonical::sha256Hex(Canonical::encode($this->payload()));
    }

    public function signingBytes(): string
    {
        return Canonical::signingBytes(DomainSeparation::TAG, $this->objectType(), $this->payload());
    }

    public function signWith(string $secretSeedHex): string
    {
        return Canonical::sign($this->signingBytes(), $secretSeedHex);
    }

    public function signatureValidFor(string $signatureHex, string $publicKeyHex): bool
    {
        return Canonical::verify($this->signingBytes(), $signatureHex, $publicKeyHex);
    }
}
