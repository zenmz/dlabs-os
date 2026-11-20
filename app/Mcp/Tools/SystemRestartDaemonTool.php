<?php

namespace App\Mcp\Tools;

use App\Services\System\DaemonHealthService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class SystemRestartDaemonTool extends Tool
{
    protected string $name = 'system.restart_daemon';

    protected string $description = 'Safely restarts one background daemon unit (e.g. p2p, metrics, dcode) for autonomous self-healing, with audit logging.';

    public function __construct(private DaemonHealthService $healthService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'slug' => $schema->string()
                ->description('Slug of the daemon unit to restart (e.g. "p2p", "metrics", "dcode").')
                ->required(),
            'reason' => $schema->string()
                ->description('Reason or symptom that prompted the restart (e.g. "P2P connection timeout", "High RSS memory leak").'),
        ];
    }

    public function handle(Request $request): Response
    {
        $slug = trim((string) $request->get('slug'));
        if ($slug === '') {
            return Response::error('Parameter "slug" is required.');
        }

        $reason = (string) ($request->get('reason') ?? 'Self-healing triggered by AI Agent');

        try {
            $result = $this->healthService->restartDaemon(
                slug: $slug,
                reason: $reason,
                actorType: 'agent',
                actorName: 'AI Autonomous Agent',
            );

            return Response::json([
                'ok' => true,
                'slug' => $slug,
                'message' => "Daemon unit '{$slug}' restarted for self-healing.",
                'result' => $result,
            ]);
        } catch (Throwable $e) {
            return Response::error("Failed to restart daemon '{$slug}': ".$e->getMessage());
        }
    }
}
