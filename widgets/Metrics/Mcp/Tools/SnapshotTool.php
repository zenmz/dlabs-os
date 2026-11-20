<?php

namespace App\Widgets\Metrics\Mcp\Tools;

use Illuminate\Support\Facades\Http;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use Throwable;

#[IsReadOnly]
class SnapshotTool extends Tool
{
    private const DAEMON_URL = 'http://127.0.0.1:3030/snapshot';

    protected string $name = 'metrics.snapshot';

    protected string $description = 'CURRENT system metrics sample (CPU/RAM/disk) from the metricsd daemon. Use when the user asks how much CPU/RAM is in use now or how much storage is left.';

    public function handle(Request $request): Response
    {
        try {
            $response = Http::timeout(3)->get(self::DAEMON_URL);
        } catch (Throwable $e) {
            return Response::error('Cannot reach the metricsd daemon: '.$e->getMessage());
        }

        if ($response->status() === 503) {
            return Response::error('The metricsd daemon has no sample yet (just started).');
        }

        if (! $response->successful()) {
            return Response::error("The metricsd daemon replied with status {$response->status()}.");
        }

        return Response::json($response->json());
    }
}
