<?php

namespace App\Services;

use App\Support\AichatdTransport;
use Illuminate\Support\Str;
use Throwable;

/**
 * One-shot prompt ke daemon ai-chat (Claude Code CLI) — kirim satu teks, dapat
 * satu balasan, tanpa sesi chat persisten / logging / cost-cap (itu domain widget
 * AiChat). Plumbing generik CORE supaya fitur lain (mis. pantun harian widget
 * greeting) bisa memanggil AI TANPA bergantung pada widget ai-chat — hanya butuh
 * daemon-nya lewat TCP loopback di config core (services.aichatd.port). Acid test aman:
 * hapus app/Widgets/AiChat → service ini balas null (fallback bersih), core tetap boot.
 *
 * Semua kegagalan (AI mati, daemon tak jalan, timeout, error) → null, biar pemanggil
 * cukup cek null untuk fallback.
 */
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

        // Sesi sekali-pakai: UUID baru + started=false → daemon menjalankan satu giliran
        // lalu sesi bisa di-evict saat idle. Tak ada MCP/append_prompt (pantun tak butuh
        // tool/memory), biar ringan & murah.
        $sessionId = (string) Str::uuid();

        $timeout = max(5, (int) ($opts['timeout'] ?? 120));

        // Lihat AiChatService::sendMessage(): batas eksekusi PHP bawaan lebih pendek dari
        // satu giliran AI, jadi ia yang memutus duluan kalau tidak dinaikkan di sini.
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
                    // Daemon mengharap dict (JSON object), bukan array — kosongkan
                    // dengan objek (pantun tak butuh MCP tool).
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
