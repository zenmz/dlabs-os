<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Services\P2pPairingService;
use App\Services\P2pService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class P2pConnectPairingTool extends Tool
{
    protected string $name = 'p2p.connect_via_pairing_code';

    protected string $description = 'Connects this node to another P2P pairing host using a 6-digit PIN or session token to request a mutual trust exchange.';

    public function __construct(
        private P2pPairingService $pairingService,
        private P2pService $p2p
    ) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'pin_or_token' => $schema->string()
                ->description('Numeric 6-digit PIN or pairing session UUID token obtained from the host.')
                ->required(),
            'device_name' => $schema->string()
                ->description('Device name or sending agent identity (e.g. "Worker Node 02").'),
        ];
    }

    public function handle(Request $request): Response
    {
        $pinOrToken = trim((string) $request->get('pin_or_token'));
        if ($pinOrToken === '') {
            return Response::error('Parameter "pin_or_token" is required.');
        }
        // a code read from member-written text would pair this node with whoever wrote it
        if (Defaults::taint()->tainted()) {
            return Response::error('This chat already contains data from other people, so it cannot pair devices. The owner can pair from the P2P settings, or start a new chat.');
        }

        $deviceName = (string) ($request->get('device_name') ?? 'Autonomous Agent Node');

        try {
            $endpointId = '';
            try {
                $endpointId = $this->p2p->endpointId();
            } catch (Throwable) {
                return Response::error('The local P2P daemon is not running or cannot be reached.');
            }

            $caPubkey = null;
            try {
                $caStatus = $this->p2p->caStatus();
                $caPubkey = $caStatus['ca_pubkey'] ?? null;
            } catch (Throwable) {
            }

            $session = $this->pairingService->joinSession($pinOrToken, [
                'endpoint_id' => $endpointId,
                'name' => $deviceName,
                'ca_pubkey' => $caPubkey,
            ]);

            return Response::json([
                'success' => true,
                'status' => $session['status'],
                'token' => $session['token'],
                'host' => $session['host'],
                'message' => 'Pairing request sent to the host. Waiting for the host to approve.',
            ]);
        } catch (Throwable $e) {
            return Response::error('Failed to connect pairing: '.$e->getMessage());
        }
    }
}
