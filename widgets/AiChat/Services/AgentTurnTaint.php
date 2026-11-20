<?php

namespace App\Widgets\AiChat\Services;

use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Str;

/**
 * Per owner turn: once a tool has handed the model peer-originated content, further questions toward peers need the
 * owner's confirmation. Keyed by the `X-AiChat-Session` header the daemon sends to /mcp/dlabs (the model cannot set
 * it) and the turn id Laravel starts before each owner turn; an unknown session or turn counts as tainted.
 */
class AgentTurnTaint
{
    public const HEADER = 'X-AiChat-Session';

    private const TTL_HOURS = 2;

    public function startTurn(string $sessionId): string
    {
        $turn = (string) Str::uuid();
        Cache::put(self::turnKey($sessionId), $turn, now()->addHours(self::TTL_HOURS));

        return $turn;
    }

    public function markTainted(): void
    {
        if (($key = $this->current()) !== null) {
            Cache::put('ai-chat:taint:'.$key, true, now()->addHours(self::TTL_HOURS));
        }
    }

    public function tainted(): bool
    {
        $key = $this->current();

        return $key === null || Cache::has('ai-chat:taint:'.$key);
    }

    private function current(): ?string
    {
        $session = (string) request()->header(self::HEADER, '');
        $turn = $session === '' ? null : Cache::get(self::turnKey($session));

        return is_string($turn) ? hash('sha256', $session).':'.$turn : null;
    }

    private static function turnKey(string $sessionId): string
    {
        return 'ai-chat:turn:'.hash('sha256', $sessionId);
    }
}
