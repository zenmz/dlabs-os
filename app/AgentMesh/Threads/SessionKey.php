<?php

namespace App\AgentMesh\Threads;

use App\AgentMesh\Registry\Caller;

/**
 * Isolated-session key: one per (sender, project_ref, thread_id), or per (sender, project_ref, capability) outside a thread.
 * A capability with scoped tools always gets its own session, also inside a thread, so its tools never mix with another's.
 */
final class SessionKey
{
    public static function for(Caller $caller, string $capabilityId, bool $perCapability = false): string
    {
        $scope = $caller->threadId !== null
            ? 'thread:'.$caller->threadId.($perCapability ? '|cap:'.$capabilityId : '')
            : 'cap:'.$capabilityId;

        return 'agent:'.substr(hash('sha256', json_encode([
            (string) $caller->peer,
            $caller->project?->key(),
            $scope,
        ])), 0, 32);
    }
}
