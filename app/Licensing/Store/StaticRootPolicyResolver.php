<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;

/** Implementasi sederhana: array tetap epoch->RootPolicy (config atau fixture test). */
final readonly class StaticRootPolicyResolver implements RootPolicyResolver
{
    /** @param array<int, RootPolicy> $policiesByEpoch */
    public function __construct(private array $policiesByEpoch) {}

    public function forEpoch(int $epoch): ?RootPolicy
    {
        return $this->policiesByEpoch[$epoch] ?? null;
    }
}
