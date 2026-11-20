<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Contracts\ContactBudget;
use Illuminate\Support\Facades\Cache;

/** The node's daily budget for answering peers: the same contact cap as the DChat and legacy contact paths. */
class AgentContactBudget implements ContactBudget
{
    public function __construct(private AiChatService $aiChat) {}

    public function exhausted(): bool
    {
        $cap = (float) $this->aiChat->guardConfig()['contact_daily_cost_cap'];

        return $cap <= 0 || (float) Cache::get(AiChatService::contactDailyCostCacheKey(), 0) >= $cap;
    }
}
