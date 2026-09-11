<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

/**
 * Parameter Argon2id envelope (45-key-protection.md, default v1 —
 * docs/ADR.md §3 Default v1: "64 MiB, 3 iterasi, parallelism 1").
 * `parallelism` disimpan sbg metadata deklaratif — `sodium_crypto_pwhash()`
 * (libsodium) memakai lanes=1 tetap secara internal, jadi field ini
 * informational, bukan parameter yang benar-benar diteruskan ke KDF.
 */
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
