<?php

namespace App\Licensing\Cert;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Root rotation requires both the old and the new root threshold; verified in ChainVerifier. */
final readonly class RootRotation extends SignedStruct
{
    /**
     * @param  array<int, array{key_id: string, signature: string}>  $oldRootSignatures
     * @param  array<int, array{key_id: string, signature: string}>  $newRootSignatures
     */
    public function __construct(
        public string $networkId,
        public string $oldPolicyHash,
        public RootPolicy $newPolicy,
        public array $oldRootSignatures,
        public array $newRootSignatures,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_ROOT_ROTATION;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'old_policy_hash' => $this->oldPolicyHash,
            'new_policy' => $this->newPolicy->payload(),
        ];
    }
}
