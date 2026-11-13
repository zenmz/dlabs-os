<?php

namespace App\Mcp\Tools;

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

    protected string $description = 'Menghubungkan node ini ke host pairing P2P lain menggunakan PIN 6-digit atau token sesi untuk meminta pertukaran kepercayaan mutual.';

    public function __construct(
        private P2pPairingService $pairingService,
        private P2pService $p2p
    ) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'pin_or_token' => $schema->string()
                ->description('PIN 6-digit numerik atau token UUID sesi pairing yang diperoleh dari host.')
                ->required(),
            'device_name' => $schema->string()
                ->description('Nama perangkat atau identitas agent pengirim (contoh: "Worker Node 02").'),
        ];
    }

    public function handle(Request $request): Response
    {
        $pinOrToken = trim((string) $request->get('pin_or_token'));
        if ($pinOrToken === '') {
            return Response::error('Parameter "pin_or_token" wajib diisi.');
        }

        $deviceName = (string) ($request->get('device_name') ?? 'Autonomous Agent Node');

        try {
            $endpointId = '';
            try {
                $endpointId = $this->p2p->endpointId();
            } catch (Throwable) {
                return Response::error('Daemon P2P lokal belum aktif atau tidak dapat dijangkau.');
            }

            $caPubkey = null;
            try {
                $caStatus = $this->p2p->caStatus();
                $caPubkey = $caStatus['ca_pubkey'] ?? null;
            } catch (Throwable) {}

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
                'message' => 'Permintaan pairing berhasil dikirim ke host. Menunggu konfirmasi persetujuan dari host.',
            ]);
        } catch (Throwable $e) {
            return Response::error('Gagal menghubungkan pairing: '.$e->getMessage());
        }
    }
}
