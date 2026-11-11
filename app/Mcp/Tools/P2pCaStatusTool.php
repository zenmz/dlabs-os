<?php

namespace App\Mcp\Tools;

use App\Services\P2pService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class P2pCaStatusTool extends Tool
{
    protected string $name = 'p2p.ca_status';

    protected string $description = 'Memeriksa status root of trust komunitas P2P dan sertifikat keanggotaan node saat ini (status founder, public key CA, membership certificate, dan daftar trusted CA).';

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
