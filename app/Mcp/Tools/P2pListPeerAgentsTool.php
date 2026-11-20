<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Services\P2pAgentService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use Throwable;

#[IsReadOnly]
class P2pListPeerAgentsTool extends Tool
{
    protected string $name = 'p2p.list_peer_agents';

    protected string $description = 'Lists the AI agents and peer contacts available on the P2P mesh with their online/offline status and roles.';

    public function __construct(private P2pAgentService $agent) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'role' => $schema->string()->description('Filter by agent role (optional, e.g. "architect", "backend", "qa")'),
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

            if ($agents !== []) {
                Defaults::taint()->markTainted();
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
