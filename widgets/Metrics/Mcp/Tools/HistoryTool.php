<?php

namespace App\Widgets\Metrics\Mcp\Tools;

use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use Throwable;

#[IsReadOnly]
class HistoryTool extends Tool
{
    private const DAEMON_URL = 'http://127.0.0.1:3030/history';

    protected string $name = 'metrics.history';

    protected string $description = 'System metrics history (CPU/RAM/disk) from the metricsd daemon. No arguments: the last ~120 samples (live, full resolution). With range (e.g. "1h", "24h") and optional step (e.g. "5m"): queried from long-term storage and downsampled. Use when the user asks about usage trends, not just the current value (use metrics.snapshot for that).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'range' => $schema->string()->description('Go duration, e.g. "1h", "24h", "7d". Leave empty for the live ring buffer.'),
            'step' => $schema->string()->description('Downsample interval, e.g. "1m", "5m". Defaults to 1 minute, only used when range is set.'),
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
            return Response::error('Cannot reach the metricsd daemon: '.$e->getMessage());
        }

        if (! $response->successful()) {
            return Response::error("The metricsd daemon replied with status {$response->status()}: ".$response->body());
        }

        return Response::json($response->json());
    }
}
