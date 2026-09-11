<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

/** Ciphertext XChaCha20-Poly1305 (AEAD) — nonce 24-byte + ciphertext (incl. tag), hex-encoded. */
final readonly class CipherEnvelope
{
    public const string ALGORITHM = 'xchacha20-poly1305';

    public function __construct(
        public string $nonceHex,
        public string $ciphertextHex,
    ) {}

    public function toArray(): array
    {
        return [
            'algorithm' => self::ALGORITHM,
            'nonce' => $this->nonceHex,
            'ciphertext' => $this->ciphertextHex,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            nonceHex: $data['nonce'],
            ciphertextHex: $data['ciphertext'],
        );
    }
}
