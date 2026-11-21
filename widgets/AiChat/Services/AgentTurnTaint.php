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

    /** Any `X-AiChat-Session` header, known or not: without one the caller is not an assistant chat (the owner's own MCP client). */
    public function tracked(): bool
    {
        return (string) request()->header(self::HEADER, '') !== '';
    }

    public function markTainted(): void
    {
        $session = $this->session();
        if ($session !== null && $session->peer_data_at === null) {
            $session->forceFill(['peer_data_at' => now()])->save();
        }
    }

    /** Scope of the assistant chat behind this request (see AiChatSession::scope); null for unscoped, unknown, or contact sessions. */
    public function scope(): ?array
    {
        return $this->session()?->scope;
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
