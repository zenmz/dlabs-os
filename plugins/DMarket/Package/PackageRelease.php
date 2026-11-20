<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Content-addressed release signed by a ReleaseSignerCert; `artifact_hash` binds the zip bytes, `manifest_hash` the manifest inside. */
final readonly class PackageRelease extends SignedStruct
{
    public const string FORMAT_PLUGIN_ZIP = 'dlabsos-plugin-zip';

    public const string FORMAT_WIDGET_ZIP = 'dlabsos-widget-zip';

    public const string PLATFORM_ANY = 'any';

    public const string SOURCE_PROTECTION_NONE = 'none';

    public const string SOURCE_PROTECTION_PHP_LOADER_V1 = 'dlabs-php-loader-v1';

    public function __construct(
        public string $networkId,
        public string $releaseId,
        public string $productId,
        public string $version,
        public string $artifactHash,
        public int $artifactSize,
        public string $artifactFormat,
        public string $platform,
        public string $minKernel,
        public ?string $maxKernel,
        public string $manifestHash,
        public string $sourceProtection,
        public string $releaseSignerCertId,
        public int $issuedAt,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_PACKAGE_RELEASE;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'release_id' => $this->releaseId,
            'product_id' => $this->productId,
            'version' => $this->version,
            'artifact_hash' => $this->artifactHash,
            'artifact_size' => $this->artifactSize,
            'artifact_format' => $this->artifactFormat,
            'platform' => $this->platform,
            'compatibility' => ['min_kernel' => $this->minKernel, 'max_kernel' => $this->maxKernel],
            'manifest_hash' => $this->manifestHash,
            'source_protection' => $this->sourceProtection,
            'release_signer_cert_id' => $this->releaseSignerCertId,
            'issued_at' => $this->issuedAt,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->releaseId, $this->productId, $this->version,
            $this->artifactHash, $this->artifactSize, $this->artifactFormat, $this->platform,
            $this->minKernel, $this->maxKernel, $this->manifestHash, $this->sourceProtection,
            $this->releaseSignerCertId, $this->issuedAt, $signature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    public static function fromArray(array $data): self
    {
        $compatibility = $data['compatibility'] ?? [];

        return new self(
            networkId: $data['network_id'],
            releaseId: $data['release_id'],
            productId: $data['product_id'],
            version: $data['version'],
            artifactHash: $data['artifact_hash'],
            artifactSize: $data['artifact_size'],
            artifactFormat: $data['artifact_format'],
            platform: $data['platform'],
            minKernel: $compatibility['min_kernel'] ?? '0.0.0',
            maxKernel: $compatibility['max_kernel'] ?? null,
            manifestHash: $data['manifest_hash'],
            sourceProtection: $data['source_protection'],
            releaseSignerCertId: $data['release_signer_cert_id'],
            issuedAt: $data['issued_at'],
            signature: $data['signature'] ?? '',
            schemaVersion: $data['schema_version'],
        );
    }

    /** `any` matches every platform. */
    public function runsOn(string $platform): bool
    {
        return $this->platform === self::PLATFORM_ANY || $this->platform === $platform;
    }
}
