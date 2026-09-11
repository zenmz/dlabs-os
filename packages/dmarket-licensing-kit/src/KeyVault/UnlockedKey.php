<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

use App\Commerce\SigningKey;
use App\Licensing\Canonical;

/**
 * Private key seed (32-byte ed25519) hidup HANYA sebagai instance ini, di
 * memory proses pemanggil — tak pernah diserialize/ditulis balik ke disk/
 * log. Batasan jujur: string PHP immutable (copy-on-write) sehingga
 * `sodium_memzero()` pada string PHP tidak menjamin salinan lama di memory
 * benar-benar tersapu — sama seperti batasan bahasa GC lain, bukan klaim
 * hardening yang bisa dijanjikan di sini.
 */
final readonly class UnlockedKey implements SigningKey
{
    public function __construct(
        public string $keyRole,
        public string $publicKeyHex,
        private string $secretSeedHex,
        public int $unlockedAt,
    ) {}

    public function seedHex(): string
    {
        return $this->secretSeedHex;
    }

    /** Bentuk method dari `$publicKeyHex` — kontrak `SigningKey` (properti tak bisa dijanjikan interface). */
    public function publicKey(): string
    {
        return $this->publicKeyHex;
    }

    public function sign(string $bytes): string
    {
        return Canonical::sign($bytes, $this->secretSeedHex);
    }
}
