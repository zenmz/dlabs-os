<?php

namespace App\Licensing;

/** Base contract for signed structs: subclasses provide objectType() and payload() (everything hashed/signed except the signature). */
abstract readonly class SignedStruct
{
    abstract public function objectType(): string;

    /** @return array<string, mixed> signed fields, WITHOUT `signature`/`*_signatures`. */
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
