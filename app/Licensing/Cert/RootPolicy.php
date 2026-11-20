<?php

namespace App\Licensing\Cert;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * M-of-N root of trust; the genesis policy is baked into the build and is its own anchor.
 *
 * @phpstan-type RootKey array{key_id: string, pubkey: string}
 */
final readonly class RootPolicy extends SignedStruct
{
    /** @param RootKey[] $rootKeys */
    public function __construct(
        public string $networkId,
        public int $epoch,
        public array $rootKeys,
        public int $threshold,
        public int $validFrom,
        public ?int $validUntil,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_ROOT_POLICY;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'epoch' => $this->epoch,
            'root_keys' => array_map(
                fn (array $k) => ['key_id' => $k['key_id'], 'pubkey' => $k['pubkey']],
                $this->rootKeys
            ),
            'threshold' => $this->threshold,
            'valid_from' => $this->validFrom,
            'valid_until' => $this->validUntil,
        ];
    }

    public function isActiveAt(int $timestamp): bool
    {
        if ($timestamp < $this->validFrom) {
            return false;
        }

        return $this->validUntil === null || $timestamp <= $this->validUntil;
    }

    /**
     * Counts valid signatures unique per pubkey (not key_id) so one private key cannot meet the threshold alone.
     *
     * @param  array<int, array{key_id: string, signature: string}>  $signatures
     */
    public function verifyThresholdSignatures(array $signatures, string $signingBytes): bool
    {
        // Reject threshold < 1 (would pass with no signature) or above the root key count (never reachable).
        if ($this->threshold < 1 || count($this->rootKeys) < $this->threshold) {
            return false;
        }

        $pubkeysById = [];
        foreach ($this->rootKeys as $rootKey) {
            $pubkeysById[$rootKey['key_id']] = $rootKey['pubkey'];
        }

        $validPubkeys = [];
        foreach ($signatures as $entry) {
            $keyId = $entry['key_id'] ?? null;
            $signature = $entry['signature'] ?? null;

            if ($keyId === null || $signature === null || ! isset($pubkeysById[$keyId])) {
                continue;
            }

            if (Canonical::verify($signingBytes, $signature, $pubkeysById[$keyId])) {
                $validPubkeys[$pubkeysById[$keyId]] = true;
            }
        }

        return count($validPubkeys) >= $this->threshold;
    }
}
