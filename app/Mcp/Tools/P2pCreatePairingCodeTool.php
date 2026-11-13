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

    protected string $description = 'Menerbitkan kode pairing live ephemeral (PIN 6-digit numerik dan payload URI QR) untuk menghubungkan node workspace atau peer agent baru secara aman.';

    public function __construct(private P2pPairingService $pairingService) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'label' => $schema->string()
                ->description('Label atau keterangan opsional untuk sesi pairing (contoh: "Pairing Staging Agent").'),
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
                'message' => 'Sesi pairing berhasil dibuat. Bagikan PIN 6-digit atau QR payload ke node klien.',
            ]);
        } catch (Throwable $e) {
            return Response::error('Gagal membuat kode pairing: '.$e->getMessage());
        }
    }
}
