<?php

namespace App\Support\Release;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Artefak rilis core yang ditandatangani release-signer — key TERPISAH dari license issuer,
 * supaya mirror yang mendistribusikan artefak tak bisa menukar byte-nya.
 *
 * Bentuknya mengikuti `App\Plugins\DMarket\Package\PackageRelease`; yang disalin POLANYA,
 * bukan kelasnya. Inti tak boleh bergantung pada plugin (ADR-003), dan `core:bundle` harus
 * tetap bisa ditandatangani di mesin yang DMarket-nya tak terpasang.
 *
 * `artifact_hash` mengikat byte arsip final, `manifest_hash` mengikat `MANIFEST.json` DI
 * DALAM arsip itu — dua-duanya ikut ditandatangani supaya isi manifest tak bisa ditukar
 * tanpa merusak tanda tangan.
 */
final readonly class CoreRelease extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $releaseId,
        public string $version,
        public string $os,
        public string $arch,
        public string $commit,
        public string $artifactHash,
        public int $artifactSize,
        public string $manifestHash,
        public string $releaseSignerCertId,
        public int $issuedAt,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_CORE_RELEASE;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'release_id' => $this->releaseId,
            'version' => $this->version,
            'os' => $this->os,
            'arch' => $this->arch,
            'commit' => $this->commit,
            'artifact_hash' => $this->artifactHash,
            'artifact_size' => $this->artifactSize,
            'manifest_hash' => $this->manifestHash,
            'release_signer_cert_id' => $this->releaseSignerCertId,
            'issued_at' => $this->issuedAt,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->releaseId, $this->version, $this->os, $this->arch,
            $this->commit, $this->artifactHash, $this->artifactSize, $this->manifestHash,
            $this->releaseSignerCertId, $this->issuedAt, $signature, $this->schemaVersion,
        );
    }

    /** @return array<string, mixed> */
    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    /** @param  array<string, mixed>  $data */
    public static function fromArray(array $data): self
    {
        return new self(
            (string) ($data['network_id'] ?? ''),
            (string) ($data['release_id'] ?? ''),
            (string) ($data['version'] ?? ''),
            (string) ($data['os'] ?? ''),
            (string) ($data['arch'] ?? ''),
            (string) ($data['commit'] ?? ''),
            (string) ($data['artifact_hash'] ?? ''),
            (int) ($data['artifact_size'] ?? 0),
            (string) ($data['manifest_hash'] ?? ''),
            (string) ($data['release_signer_cert_id'] ?? ''),
            (int) ($data['issued_at'] ?? 0),
            (string) ($data['signature'] ?? ''),
            (int) ($data['schema_version'] ?? DomainSeparation::SCHEMA_VERSION),
        );
    }
}
