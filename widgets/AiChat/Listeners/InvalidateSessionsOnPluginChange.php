<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\PluginChanged;
use App\Support\AichatdTransport;
use Throwable;

/**
 * Saat plugin/widget berubah (install/uninstall), suruh aichatd men-disconnect client cached-nya
 * (POST /v1/invalidate via unix socket). Turn berikutnya tiap sesi rebuild client → reconnect ke
 * MCP server Laravel → daftar tool fresh (tool plugin baru muncul / yang dicopot hilang) tanpa
 * user harus mulai obrolan baru. Best-effort: daemon mati/tak ada tak boleh menggagalkan rebuild.
 */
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
            // aichatd mati/tak terjangkau — abaikan; sesi baru tetap dapat tool terbaru.
        }
    }
}
