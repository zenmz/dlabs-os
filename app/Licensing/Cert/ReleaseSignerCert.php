<?php

namespace App\Licensing\Cert;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Sertifikat penanda tangan release package — SENGAJA key terpisah dari
 * license issuer, supaya reseller/mirror tak bisa menyisipkan bytes
 * artifact berbeda hanya karena mereka punya cert lisensi.
 * 40-package-delivery.md.
 */
final readonly class ReleaseSignerCert extends SignedStruct
{
    /**
     * @param  string[]  $productScope
     * @param  array<int, array{key_id: string, signature: string}>  $rootSignatures
     */
    public function __construct(
        public string $networkId,
        public string $certId,
        public string $holderPubkey,
        public array $productScope,
        public int $notBefore,
        public int $notAfter,
        public int $rootEpoch,
        public array $rootSignatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_RELEASE_SIGNER_CERT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'cert_id' => $this->certId,
            'holder_pubkey' => $this->holderPubkey,
            'product_scope' => array_values($this->productScope),
            'capabilities' => ['package.release'],
            'not_before' => $this->notBefore,
            'not_after' => $this->notAfter,
            'root_epoch' => $this->rootEpoch,
        ];
    }

    public function isValidAt(int $timestamp): bool
    {
        return $timestamp >= $this->notBefore && $timestamp <= $this->notAfter;
    }

    public function allowsProduct(string $productId): bool
    {
        return ProductScope::matches($this->productScope, $productId);
    }
}
