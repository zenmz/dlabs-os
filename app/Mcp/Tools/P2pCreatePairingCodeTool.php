<?php

namespace App\Mcp\Tools;

use App\Services\P2pPairingService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class P2pCreatePairingCodeTool extends Tool
{
    protected string $name = 'p2p.create_pairing_code';

    protected string $description = 'Issues a live ephemeral pairing code (numeric 6-digit PIN and QR URI payload) to securely connect a new workspace node or peer agent.';

    public function __construct(private P2pPairingService $pairingService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'label' => $schema->string()
                ->description('Optional label or note for the pairing session (e.g. "Pairing Staging Agent").'),
        ];
    }

    public function handle(Request $request): Response
    {
        $label = $request->get('label');
        if ($label !== null) {
            $label = (string) $label;
        }

        try {
            $session = $this->pairingService->createSession($label);

            return Response::json([
                'success' => true,
                'token' => $session['token'],
                'pin' => $session['pin'],
                'qr_payload' => $session['qr_payload'],
                'expires_in_seconds' => $session['expires_in'],
                'host' => $session['host'],
                'message' => 'Pairing session created. Share the 6-digit PIN or QR payload with the client node.',
            ]);
        } catch (Throwable $e) {
            return Response::error('Failed to create pairing code: '.$e->getMessage());
        }
    }
}
