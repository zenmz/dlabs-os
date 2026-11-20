<?php

namespace App\Widgets\AiChat\Services;

use App\AgentMesh\Contracts\TurnTaint;
use App\Widgets\AiChat\Models\AiChatSession;

/**
 * Sticky per assistant session: once a tool handed the conversation peer-written content, every later send toward a
 * peer in that session needs the owner, because the text stays in the model's context. Keyed by the
 * `X-AiChat-Session` header the daemon sends to /mcp/dlabs (the model cannot set it); a missing header, an unknown
 * session, or a contact session counts as tainted. A new chat starts clean.
 */
class AgentTurnTaint implements TurnTaint
{
    public const HEADER = 'X-AiChat-Session';

    public function tainted(): bool
    {
        $session = $this->session();

        return $session === null || $session->peer_data_at !== null;
    }

    public function markTainted(): void
    {
        $session = $this->session();
        if ($session !== null && $session->peer_data_at === null) {
            $session->forceFill(['peer_data_at' => now()])->save();
        }
    }

    public static function sessionHasPeerData(string $sessionId): bool
    {
        return AiChatSession::query()->whereKey($sessionId)->whereNotNull('peer_data_at')->exists();
    }

    private function session(): ?AiChatSession
    {
        $id = (string) request()->header(self::HEADER, '');

        return $id === '' || str_starts_with($id, 'p2p-') ? null : AiChatSession::query()->find($id);
    }
}
