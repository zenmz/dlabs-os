<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Contracts\ContactBudget;

/** The node's daily budget for answering peers: the contact cap shared with DChat and legacy contact paths, counting in-flight answers. */
class AgentContactBudget implements ContactBudget
{
    public function __construct(private AiChatService $aiChat) {}

    public function exhausted(): bool
    {
        return $this->aiChat->contactBudgetExhausted();
    }
}
