<?php

namespace App\Plugins\DChat\Http\Controllers;

use App\Plugins\DChat\Models\AutoSender;
use App\Plugins\DChat\Support\NodeCapabilities;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Routing\Controller;
use Throwable;

class NodeController extends Controller
{
    /** Identitas mesin ini — dibacakan supaya node lain tahu ke mana menawarkan. */
    public function self(P2pService $p2p): JsonResponse
    {
        return response()->json([
            'endpoint_id' => $this->selfEndpointId($p2p),
            'capabilities' => NodeCapabilities::current(),
        ]);
    }

    public function autoSenders(): JsonResponse
    {
        return response()->json([
            'senders' => AutoSender::query()->orderBy('id')->get()->map(fn (AutoSender $s) => [
                'endpoint_id' => $s->endpoint_id,
                'label' => $s->label,
                'enabled_at' => $s->enabled_at?->toIso8601String(),
            ])->all(),
        ]);
    }

    /**
     * Nyalakan "terima tanpa tanya" untuk satu endpoint. Hanya dari mesin ini — tak ada
     * frame mailbox mana pun yang bisa sampai ke sini.
     */
    public function allowAutoSender(Request $request): JsonResponse
    {
        $data = $request->validate([
            'endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/'],
            'label' => ['nullable', 'string', 'max:120'],
        ]);

        AutoSender::updateOrCreate(
            ['endpoint_id' => $data['endpoint_id']],
            ['label' => $data['label'] ?? null, 'enabled_at' => now()],
        );

        return response()->json(['ok' => true]);
    }

    public function revokeAutoSender(string $endpointId): JsonResponse
    {
        AutoSender::where('endpoint_id', $endpointId)->delete();

        return response()->json(['ok' => true]);
    }

    /** Daemon mati bukan alasan permukaan ini gagal — endpoint-diri cuma ditampilkan. */
    private function selfEndpointId(P2pService $p2p): ?string
    {
        try {
            $id = $p2p->endpointId();
        } catch (Throwable) {
            return null;
        }

        return $id !== '' ? $id : null;
    }
}
