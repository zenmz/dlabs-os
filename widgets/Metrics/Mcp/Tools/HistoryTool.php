<?php

namespace App\Widgets\Metrics\Mcp\Tools;

use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

/**
 * READ. Histori metrics dari daemon metricsd (`GET http://127.0.0.1:3030/history`). Tanpa
 * `range` → ring buffer in-memory (live, resolusi penuh, ~120 sample terakhir). Dengan
 * `range` → query SQLite (downsample per `step`), cocok untuk rentang lebih panjang.
 */
class HistoryTool extends Tool
{
    private const DAEMON_URL = 'http://127.0.0.1:3030/history';

    protected string $name = 'metrics.history';

    protected string $description = 'Histori metrics sistem (CPU/RAM/disk) dari daemon metricsd. Tanpa argumen: ~120 sample terakhir (live, resolusi penuh). Dengan range (mis. "1h", "24h") + step opsional (mis. "5m"): query dari penyimpanan jangka panjang, di-downsample. Pakai saat user tanya tren pemakaian, bukan cuma angka sekarang (pakai metrics.snapshot untuk itu).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'range' => $schema->string()->description('Durasi Go, mis. "1h", "24h", "7d". Kosongkan untuk ring buffer live.'),
            'step' => $schema->string()->description('Interval downsample, mis. "1m", "5m". Default 1 menit, cuma dipakai kalau range diisi.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $range = trim((string) $request->get('range'));
        $step = trim((string) $request->get('step'));

        $query = array_filter([
            'range' => $range ?: null,
            'step' => $step ?: null,
        ]);

        try {
            $response = Http::timeout(5)->get(self::DAEMON_URL, $query);
        } catch (Throwable $e) {
            return Response::error('Daemon metricsd tidak bisa dihubungi: '.$e->getMessage());
        }

        if (! $response->successful()) {
            return Response::error("Daemon metricsd balas status {$response->status()}: ".$response->body());
        }

        return Response::json($response->json());
    }
}
