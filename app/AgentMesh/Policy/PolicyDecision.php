<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\RefusalReason;

/** `allow` runs now, `queue` waits for the owner, `refuse` answers with a reason, `unavailable` means the capability is absent. */
final readonly class PolicyDecision
{
    private function __construct(
        public string $outcome,
        public ?RefusalReason $reason = null,
        public ?string $repoPath = null,
    ) {}

    public static function allow(?string $repoPath = null): self
    {
        return new self('allow', null, $repoPath);
    }

    public static function queue(?string $repoPath = null): self
    {
        return new self('queue', null, $repoPath);
    }

    public static function refuse(RefusalReason $reason): self
    {
        return new self('refuse', $reason);
    }

    public static function unavailable(): self
    {
        return new self('unavailable');
    }

    public function allowed(): bool
    {
        return $this->outcome === 'allow' || $this->outcome === 'queue';
    }
}
