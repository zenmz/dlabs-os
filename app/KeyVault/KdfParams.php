<?php

namespace App\KeyVault;

/** Argon2id envelope parameters; `parallelism` is informational only because `sodium_crypto_pwhash()` fixes lanes=1. */
final readonly class KdfParams
{
    public const string ALGORITHM = 'argon2id';

    public function __construct(
        public string $saltHex,
        public int $memoryKib = 65536,
        public int $iterations = 3,
        public int $parallelism = 1,
    ) {}

    public static function generate(): self
    {
        return new self(bin2hex(random_bytes(SODIUM_CRYPTO_PWHASH_SALTBYTES)));
    }

    public function toArray(): array
    {
        return [
            'algorithm' => self::ALGORITHM,
            'salt' => $this->saltHex,
            'memory_kib' => $this->memoryKib,
            'iterations' => $this->iterations,
            'parallelism' => $this->parallelism,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            saltHex: $data['salt'],
            memoryKib: $data['memory_kib'],
            iterations: $data['iterations'],
            parallelism: $data['parallelism'],
        );
    }
}
