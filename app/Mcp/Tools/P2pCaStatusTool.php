<?php

namespace App\Mcp\Tools;

use App\Services\P2pService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;
use Throwable;

#[IsReadOnly]
class P2pCaStatusTool extends Tool
{
    protected string $name = 'p2p.ca_status';

    protected string $description = 'Checks the P2P community root of trust and this node\'s membership certificate (founder status, CA public key, membership certificate, and trusted CA list).';

    public function __construct(private P2pService $p2p) {}

    public function schema(JsonSchema $schema): array
    {
        return [];
    }

    public function handle(Request $request): Response
    {
        try {
            $status = $this->p2p->caStatus();

            return Response::json($status);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
