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
class P2pMailboxDiagnosticsTool extends Tool
{
    protected string $name = 'p2p.mailbox_diagnostics';

    protected string $description = 'Inspects diagnostics of the P2P store-and-forward mailbox queue (outbox queue, pending inbox, disk capacity, per-app distribution, and health status).';

    public function __construct(private P2pService $p2p) {}

    public function schema(JsonSchema $schema): array
    {
        return [];
    }

    public function handle(Request $request): Response
    {
        try {
            $diagnostics = $this->p2p->mailboxDiagnostics();

            return Response::json($diagnostics);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
