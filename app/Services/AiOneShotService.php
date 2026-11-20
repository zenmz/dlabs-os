<?php

namespace App\Services;

use App\Support\AichatdTransport;
use Illuminate\Support\Str;
use Throwable;

/** One-shot prompt to the ai-chat daemon; returns null on any failure so callers can fall back. */
class AiOneShotService
{
    public function __construct(private AiConfigService $config) {}

    public function prompt(string $text, array $opts = []): ?string
    {
        $config = $this->config->get();

        if (! ($config['enabled'] ?? false)) {
            return null;
        }

        $provider = $config['default_provider'] ?? 'claude';
        $model = (string) ($opts['model'] ?? $config['providers'][$provider]['default_model'] ?? '');

        // Throwaway session: new UUID, no MCP/append_prompt, evicted by the daemon when idle.
        $sessionId = (string) Str::uuid();

        $timeout = max(5, (int) ($opts['timeout'] ?? 120));

        // PHP's default execution limit is shorter than one AI turn (see AiChatService::sendMessage).
        @set_time_limit($timeout + 30);

        try {
            $response = AichatdTransport::client()
                ->timeout($timeout)
                ->connectTimeout(5)
                ->post("/v1/sessions/{$sessionId}/messages", [
                    'text' => $text,
                    'started' => false,
                    'model' => $model !== '' ? $model : null,
                    'effort' => $opts['effort'] ?? null,
                    'append_prompt' => null,
                    // The daemon expects a JSON object, not an array.
                    'mcp_servers' => (object) [],
                ]);
        } catch (Throwable) {
            return null;
        }

        if ($response->failed()) {
            return null;
        }

        $reply = trim((string) $response->json('reply', ''));

        return $reply !== '' ? $reply : null;
    }
}
