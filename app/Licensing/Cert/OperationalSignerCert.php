<?php

namespace App\Licensing\Cert;

use App\Licensing\Capability;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;
use InvalidArgumentException;

/**
 * Sertifikat operational signer (hangat, machine-bound) — melakukan
 * penjualan harian sehari-hari atas nama root. `quota: null` berarti
 * unlimited, HANYA sah untuk operational admin (bukan reseller).
 * 10-trust-chain.md.
 */
final readonly class OperationalSignerCert extends SignedStruct
{
    /**
     * @param  string[]  $capabilities  nilai Capability::value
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
        // Gerbang capability ditaruh DI SINI, bukan di form, karena form bukan
        // satu-satunya jalan masuk: CLI ceremony (`governance:cert:sign-struct`
        // dengan --payload-file) membangun struct ini langsung lewat
        // `CertResolver::buildFromPayload()`, dan jalur itulah yang dipakai di
        // produksi — jalur UI-nya sendiri dipagari `allow_insecure_ui_bootstrap`
        // dan menyebut dirinya prototipe.
        //
        // Tanpa pemeriksaan di titik ini, `"capabilities": ["issue"]` tetap
        // menghasilkan cert bertanda tangan root yang sah tapi MANDUL, dan
        // gagalnya baru muncul jauh kemudian sebagai "tak punya capability
        // catalog.publish".
        foreach ($capabilities as $capability) {
            if (! is_string($capability) || Capability::tryFrom($capability) === null) {
                throw new InvalidArgumentException(
                    'Capability tak dikenal: '.var_export($capability, true).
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
