<?php

namespace App\Mcp\Tools;

use App\Services\P2pAgentService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class P2pListPeerAgentsTool extends Tool
{
    protected string $name = 'p2p.list_peer_agents';

    protected string $description = 'Melihat daftar agen AI dan kontak peer yang tersedia di jaringan mesh P2P beserta status online/offline dan perannya.';

    public function __construct(private P2pAgentService $agent) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'role' => $schema->string()->description('Filter berdasarkan peran agen (opsional, misal "architect", "backend", "qa")'),
        ];
    }

    public function handle(Request $request): Response
    {
        try {
            $agents = $this->agent->listPeerAgents();
            $roleFilter = trim((string) $request->get('role'));

            if ($roleFilter !== '') {
                $agents = array_values(array_filter($agents, fn ($a) => strcasecmp($a['role'] ?? '', $roleFilter) === 0));
            }

            return Response::json([
                'count' => count($agents),
                'agents' => $agents,
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
