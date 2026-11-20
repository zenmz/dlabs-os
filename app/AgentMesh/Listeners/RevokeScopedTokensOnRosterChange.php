<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\Events\RosterChanged;

class RevokeScopedTokensOnRosterChange
{
    public function __construct(private ScopedTokens $tokens) {}

    public function handle(RosterChanged $event): void
    {
        foreach ($event->removed as $endpointId) {
            $this->tokens->revoke($endpointId, $event->project);
        }
    }
}
