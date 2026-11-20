<?php

namespace App\AgentMesh\Policy;

use Illuminate\Support\Facades\RateLimiter;

/** Answering-node limits per peer, independent of what the asker sets. */
class MeshRateLimits
{
    public const REQUESTS_PER_MINUTE = 6;

    public const ACTIONS_PER_DAY = 20;

    public const ASSIGNS_PER_DAY = 20;

    public const AUDIT_DROPS_PER_HOUR = 30;

    /** Counts every request from the peer, refused ones included; false when over 6 per minute. */
    public function minute(string $sender): bool
    {
        return $this->take("agent-mesh:req:{$sender}", self::REQUESTS_PER_MINUTE, 60);
    }

    /** Counts actions and assignments of a member; false when over the daily limit. */
    public function daily(string $sender, string $kind): bool
    {
        return match ($kind) {
            'action' => $this->take("agent-mesh:action:{$sender}", self::ACTIONS_PER_DAY, 86400),
            'assign' => $this->take("agent-mesh:assign:{$sender}", self::ASSIGNS_PER_DAY, 86400),
            default => true,
        };
    }

    /** Caps audit rows for traffic that is dropped anyway (strangers, malformed, non-creator rosters). */
    public function auditDrop(string $sender): bool
    {
        return $this->take("agent-mesh:audit-drop:{$sender}", self::AUDIT_DROPS_PER_HOUR, 3600);
    }

    private function take(string $key, int $max, int $decay): bool
    {
        if (RateLimiter::tooManyAttempts($key, $max)) {
            return false;
        }
        RateLimiter::hit($key, $decay);

        return true;
    }
}
