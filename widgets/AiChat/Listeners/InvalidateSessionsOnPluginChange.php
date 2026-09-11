<?php

namespace App\Widgets\AiChat\Listeners;

use App\Events\PluginChanged;
use Illuminate\Support\Facades\Http;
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
            Http::withOptions([
                'curl' => [CURLOPT_UNIX_SOCKET_PATH => config('services.aichatd.socket')],
            ])
                ->connectTimeout(2)
                ->timeout(5)
                ->post('http://localhost/v1/invalidate');
        } catch (Throwable) {
            // aichatd mati/tak terjangkau — abaikan; sesi baru tetap dapat tool terbaru.
        }
    }
}
