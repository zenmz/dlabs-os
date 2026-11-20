<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\RefusalReason;
use Closure;

/**
 * Package-owned checks layered on AgentPolicy: they can only refuse (reason `package_gate`), never allow what core refused.
 * Also lists the capabilities that read files, which AgentPolicy jails to `repoOf(project_ref)`.
 */
class PolicyGates
{
    /** @var array<string, list<Closure(PolicyRequest): bool>> */
    private array $gates = [];

    /** @var array<string, true> */
    private array $repoScoped = [];

    /** @var array<string, true> */
    private array $focusExempt = [];

    /** @param  Closure(PolicyRequest): bool  $allows  false refuses */
    public function gate(string $capabilityId, Closure $allows): void
    {
        $this->gates[$capabilityId][] = $allows;
    }

    public function readsRepo(string $capabilityId): void
    {
        $this->repoScoped[$capabilityId] = true;
    }

    /** A read the package still answers while the owner is in focus (e.g. free/busy); `core.presence` always is. */
    public function focusExempt(string $capabilityId): void
    {
        $this->focusExempt[$capabilityId] = true;
    }

    public function isFocusExempt(string $capabilityId): bool
    {
        return isset($this->focusExempt[$capabilityId]);
    }

    public function isRepoScoped(string $capabilityId): bool
    {
        return isset($this->repoScoped[$capabilityId]);
    }

    public function refuses(PolicyRequest $request): ?RefusalReason
    {
        foreach ($this->gates[$request->capabilityId] ?? [] as $gate) {
            try {
                if ($gate($request) !== true) {
                    return RefusalReason::PackageGate;
                }
            } catch (\Throwable $e) {
                report($e);

                return RefusalReason::PackageGate;
            }
        }

        return null;
    }
}
