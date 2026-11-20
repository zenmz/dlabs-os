<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\PluginChanged;
use App\Support\AichatdTransport;
use Throwable;

/** Makes aichatd drop cached clients so the next turn reconnects and sees the fresh MCP tool list. */
class InvalidateSessionsOnPluginChange
{
    public function handle(PluginChanged $event): void
    {
        try {
            AichatdTransport::client()
                ->connectTimeout(2)
                ->timeout(5)
                ->post('/v1/invalidate');
        } catch (Throwable) {
            // aichatd down; new sessions still get the latest tools.
        }
    }
}
