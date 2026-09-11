<?php

namespace App\Widgets\Metrics\Mcp\Tools;

use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

/**
 * READ. Sample metrics (CPU/RAM/disk) TERKINI, diambil dari daemon metricsd
 * (`GET http://127.0.0.1:3030/snapshot`) — daemon proses terpisah, biasanya browser
 * connect langsung via SSE (`/stream`); tool ini jalur baca dari Laravel/asisten.
 */
class SnapshotTool extends Tool
{
    private const DAEMON_URL = 'http://127.0.0.1:3030/snapshot';

    protected string $name = 'metrics.snapshot';

    protected string $description = 'Sample metrics sistem TERKINI (CPU/RAM/disk) dari daemon metricsd. Pakai saat user tanya "pakai CPU/RAM berapa sekarang" atau "storage masih sisa berapa".';

    public function handle(Request $request): Response
    {
        try {
            $response = Http::timeout(3)->get(self::DAEMON_URL);
        } catch (Throwable $e) {
            return Response::error('Daemon metricsd tidak bisa dihubungi: '.$e->getMessage());
        }

        if ($response->status() === 503) {
            return Response::error('Daemon metricsd belum punya sample (baru saja start).');
        }

        if (! $response->successful()) {
            return Response::error("Daemon metricsd balas status {$response->status()}.");
        }

        return Response::json($response->json());
    }
}
