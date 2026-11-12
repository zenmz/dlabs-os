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

    protected string $description = 'Melakukan restart aman terhadap satu unit daemon latar belakang (misal p2p, metrics, dcode) untuk pemulihan otonom (self-healing) dengan pencatatan audit log.';

    public function __construct(private DaemonHealthService $healthService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'slug' => $schema->string()
                ->description('Slug pengenal unit daemon yang akan direstart (contoh: "p2p", "metrics", "dcode").')
                ->required(),
            'reason' => $schema->string()
                ->description('Alasan atau gejala masalah yang mendorong restart (contoh: "P2P connection timeout", "High RSS memory leak").'),
        ];
    }

    public function handle(Request $request): Response
    {
        $slug = trim((string) $request->get('slug'));
        if ($slug === '') {
            return Response::error('Parameter "slug" wajib diisi.');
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
                'message' => "Unit daemon '{$slug}' berhasil direstart untuk pemulihan mandiri.",
                'result' => $result,
            ]);
        } catch (Throwable $e) {
            return Response::error("Gagal merestart daemon '{$slug}': ".$e->getMessage());
        }
    }
}
