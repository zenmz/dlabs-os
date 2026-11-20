<?php

namespace App\Mcp\Tools;

use App\Services\System\DaemonHealthService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use Throwable;

#[IsReadOnly]
class SystemHealthCheckTool extends Tool
{
    protected string $name = 'system.health_check';

    protected string $description = 'Checks the operational health of all background daemons supervised by drunnerd, detects failed/dead units, and reports host resource utilization (RAM & disk).';

    public function __construct(private DaemonHealthService $healthService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'filter' => $schema->string()
                ->enum(['all', 'running', 'failed'])
                ->description("Filter for the returned daemon list ('all', 'running', 'failed'). Default: 'all'.")
                ->default('all'),
        ];
    }

    public function handle(Request $request): Response
    {
        try {
            $status = $this->healthService->getDaemonsStatus();
            $filter = (string) ($request->get('filter') ?? 'all');

            if ($filter === 'failed') {
                $status['daemons'] = array_values(array_filter($status['daemons'], fn ($d) => $d['is_failed']));
            } elseif ($filter === 'running') {
                $status['daemons'] = array_values(array_filter($status['daemons'], fn ($d) => $d['is_running']));
            }

            return Response::json($status);
        } catch (Throwable $e) {
            return Response::error('Failed to check system health: '.$e->getMessage());
        }
    }
}
