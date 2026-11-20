<?php

namespace App\KeyVault;

use App\Commerce\SigningKey;
use App\Licensing\Canonical;

/** Holds the unlocked ed25519 seed in process memory only; PHP string copy-on-write means memzero cannot guarantee wiping. */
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

    /** Method form of `$publicKeyHex`, required by the `SigningKey` interface. */
    public function publicKey(): string
    {
        return $this->publicKeyHex;
    }

    public function sign(string $bytes): string
    {
        return Canonical::sign($bytes, $this->secretSeedHex);
    }
}
