<?php

namespace App\AgentMesh\Presence;

use App\AgentMesh\Models\AgentOutbound;

/**
 * The asker's view of a `core.presence` request. `presence` is one of the presence states, `offline` after
 * 15 seconds of silence, `pending` before that, or `unknown` when the answer carries no valid state;
 * `status` is the request status.
 */
class PeerPresence
{
    public const OFFLINE_AFTER_SECONDS = 15;

    /** @return array{presence: string, status: string} */
    public function of(string $corrId): array
    {
        $row = AgentOutbound::query()->find($corrId);
        if ($row === null || $row->capability !== 'core.presence') {
            return ['presence' => 'unknown', 'status' => 'unknown'];
        }
        if ($row->answered_at === null) {
            $silent = $row->created_at->lt(now()->subSeconds(self::OFFLINE_AFTER_SECONDS));

            return ['presence' => $silent ? 'offline' : 'pending', 'status' => $row->status];
        }
        $state = $row->result['data']['presence'] ?? null;

        return [
            'presence' => $row->status === 'answered' && in_array($state, PresenceService::STATES, true) ? $state : 'unknown',
            'status' => $row->status,
        ];
    }
}
