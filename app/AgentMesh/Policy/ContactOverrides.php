<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Answering\ScopedTokens;
use Illuminate\Support\Facades\DB;

/** The owner's per-contact `deny`; there is deliberately no `allow`. */
class ContactOverrides
{
    public function deny(string $endpointId): void
    {
        DB::table('agent_contact_overrides')->updateOrInsert(
            ['endpoint_id' => $endpointId],
            ['override' => 'deny', 'created_at' => now(), 'updated_at' => now()],
        );
        app(ScopedTokens::class)->revoke($endpointId);
    }

    public function clear(string $endpointId): void
    {
        DB::table('agent_contact_overrides')->where('endpoint_id', $endpointId)->delete();
    }

    public function isBlocked(string $endpointId): bool
    {
        return DB::table('agent_contact_overrides')
            ->where('endpoint_id', $endpointId)
            ->where('override', 'deny')
            ->exists();
    }

    /** @return list<string> */
    public function blocked(): array
    {
        return DB::table('agent_contact_overrides')->where('override', 'deny')->pluck('endpoint_id')->all();
    }
}
