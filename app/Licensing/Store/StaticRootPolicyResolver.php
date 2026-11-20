<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;

/** Fixed epoch->RootPolicy array (config or test fixture). */
final readonly class StaticRootPolicyResolver implements RootPolicyResolver
{
    /** @param array<int, RootPolicy> $policiesByEpoch */
    public function __construct(private array $policiesByEpoch) {}

    public function forEpoch(int $epoch): ?RootPolicy
    {
        return $this->policiesByEpoch[$epoch] ?? null;
    }
}
