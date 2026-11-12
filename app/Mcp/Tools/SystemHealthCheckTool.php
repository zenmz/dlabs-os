<?php

namespace App\Mcp\Tools;

use App\Services\System\DaemonHealthService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class SystemHealthCheckTool extends Tool
{
    protected string $name = 'system.health_check';

    protected string $description = 'Memeriksa kesehatan operasional seluruh background daemon di bawah pengawasan drunnerd, mendeteksi unit yang gagal/mati, dan melaporkan utilisasi sumber daya host (RAM & Disk).';

    public function __construct(private DaemonHealthService $healthService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'filter' => $schema->string()
                ->enum(['all', 'running', 'failed'])
                ->description("Penyaring daftar daemon yang dikembalikan ('all', 'running', 'failed'). Bawaan: 'all'.")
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
            return Response::error('Gagal memeriksa kesehatan sistem: '.$e->getMessage());
        }
    }
}
