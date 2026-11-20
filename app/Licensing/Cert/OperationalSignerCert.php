<?php

namespace App\Licensing\Cert;

use App\Licensing\Capability;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;
use InvalidArgumentException;

/** Operational signer cert; `quota: null` means unlimited and is valid only for operational admins. */
final readonly class OperationalSignerCert extends SignedStruct
{
    /**
     * @param  string[]  $capabilities  Capability::value strings
     * @param  string[]  $productScope
     * @param  array<int, array{key_id: string, signature: string}>  $rootSignatures
     */
    public function __construct(
        public string $networkId,
        public string $certId,
        public string $holderPubkey,
        public array $capabilities,
        public array $productScope,
        public ?int $quota,
        public int $notBefore,
        public int $notAfter,
        public int $rootEpoch,
        public array $rootSignatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {
        // Checked here rather than in the form because the CLI ceremony builds this struct directly; otherwise an unknown capability yields a validly signed but useless cert.
        foreach ($capabilities as $capability) {
            if (! is_string($capability) || Capability::tryFrom($capability) === null) {
                throw new InvalidArgumentException(
                    'Unknown capability: '.var_export($capability, true).
                    '. Nilai sah: '.implode(', ', array_column(Capability::cases(), 'value')).'.'
                );
            }
        }
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_OPERATIONAL_SIGNER_CERT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'cert_id' => $this->certId,
            'holder_pubkey' => $this->holderPubkey,
            'capabilities' => array_values($this->capabilities),
            'product_scope' => array_values($this->productScope),
            'quota' => $this->quota,
            'not_before' => $this->notBefore,
            'not_after' => $this->notAfter,
            'root_epoch' => $this->rootEpoch,
        ];
    }

    public function isValidAt(int $timestamp): bool
    {
        return $timestamp >= $this->notBefore && $timestamp <= $this->notAfter;
    }

    public function hasCapability(Capability $capability): bool
    {
        return in_array($capability->value, $this->capabilities, true);
    }

    public function allowsProduct(string $productId): bool
    {
        return ProductScope::matches($this->productScope, $productId);
    }
}
