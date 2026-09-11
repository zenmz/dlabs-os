<?php

namespace App\Licensing\Cert;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Sertifikat reseller — kuota TERSTRUKTUR (base_quota), scope produk &
 * kind terbatas, tak pernah unlimited. 25-reseller-delegation.md.
 * Kuota melekat ke cert_id (bukan pubkey) — cert baru mulai counter baru.
 */
final readonly class ResellerCert extends SignedStruct
{
    /**
     * @param  string[]  $productScope  pola mis. ["dlabsos-core","plugin:*","widget:{slug}"]
     * @param  string[]  $allowedKinds  subset dari ["lifetime","subscription"]
     * @param  array<int, array{key_id: string, signature: string}>  $rootSignatures
     */
    public function __construct(
        public string $networkId,
        public string $certId,
        public string $resellerPubkey,
        public ?string $displayNameHash,
        public array $productScope,
        public array $allowedKinds,
        public ?int $maxSubscriptionDays,
        public int $baseQuota,
        public string $resellerAgreementHash,
        public int $notBefore,
        public int $notAfter,
        public int $rootEpoch,
        public array $rootSignatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_RESELLER_CERT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'cert_id' => $this->certId,
            'reseller_pubkey' => $this->resellerPubkey,
            'display_name_hash' => $this->displayNameHash,
            'product_scope' => array_values($this->productScope),
            'allowed_kinds' => array_values($this->allowedKinds),
            'max_subscription_days' => $this->maxSubscriptionDays,
            'base_quota' => $this->baseQuota,
            'reseller_agreement_hash' => $this->resellerAgreementHash,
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

    public function allowsKind(string $kind): bool
    {
        return in_array($kind, $this->allowedKinds, true);
    }
}
