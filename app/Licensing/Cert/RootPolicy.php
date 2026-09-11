<?php

namespace App\Licensing\Cert;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Root of trust M-of-N (10-trust-chain.md). Genesis policy dibake ke build;
 * bukan ditandatangani siapa pun (dia SENDIRI anchor), tapi tetap punya
 * contentHash() supaya RootRotation bisa merujuk hash policy lama secara
 * tamper-evident, dan verifyThresholdSignatures() dipakai ChainVerifier
 * untuk validasi cert apa pun yang di-root-sign pada epoch ini.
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
     * Verifikasi threshold M-of-N: hitung signature UNIK (per PUBKEY) yang
     * valid terhadap $signingBytes. Cukup >= threshold, tidak wajib semua.
     *
     * Dedup per pubkey (bukan key_id): mencegah dua entri rootKeys ber-key_id
     * beda tapi pubkey sama dihitung dua kali (satu private key tak boleh
     * memenuhi threshold M-of-N sendirian). Idealnya rootKeys memang tak pernah
     * punya pubkey duplikat — ditegakkan `RootPolicyStore::save()`.
     *
     * @param  array<int, array{key_id: string, signature: string}>  $signatures
     */
    public function verifyThresholdSignatures(array $signatures, string $signingBytes): bool
    {
        // Fail-closed defensif: threshold<1 -> `count(...) >= 0` selalu true =
        // lolos TANPA signature (fail-open). threshold melebihi jumlah root key
        // (mis. state "belum bootstrap": root_keys=[] threshold=2) -> tak akan
        // pernah tercapai. Kedua kondisi tolak lebih awal.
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
