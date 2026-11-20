<?php

namespace App\AgentMesh\Threads;

use App\AgentMesh\Registry\Caller;

/** Isolated-session key: one per (sender, project_ref, thread_id), or per (sender, project_ref, capability) outside a thread. */
final class SessionKey
{
    public static function for(Caller $caller, string $capabilityId): string
    {
        $scope = $caller->threadId !== null ? 'thread:'.$caller->threadId : 'cap:'.$capabilityId;

        return 'agent:'.substr(hash('sha256', json_encode([
            (string) $caller->peer,
            $caller->project?->key(),
            $scope,
        ])), 0, 32);
    }
}
