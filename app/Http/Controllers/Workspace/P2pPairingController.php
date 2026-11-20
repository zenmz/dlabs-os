<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\P2pPairingService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use InvalidArgumentException;
use RuntimeException;
use Throwable;

/** Live pairing and LAN discovery API (6-digit PIN, ephemeral QR, mutual CA trust). */
class P2pPairingController extends Controller
{
    public function __construct(
        private P2pPairingService $pairingService
    ) {}

    /** Create a host pairing session with PIN and QR payload. */
    public function create(Request $request): JsonResponse
    {
        $label = $request->input('label');
        if ($label !== null) {
            $label = (string) $label;
        }

        try {
            $session = $this->pairingService->createSession($label);

            return response()->json($session, 201);
        } catch (Throwable $e) {
            return response()->json(['error' => 'Gagal membuat sesi pairing: '.$e->getMessage()], 500);
        }
    }

    /** Current pairing session status by token. */
    public function show(string $token): JsonResponse
    {
        $session = $this->pairingService->getSession($token);
        if (! $session) {
            return response()->json(['error' => 'Pairing session not found or expired.'], 404);
        }

        return response()->json($session);
    }

    /** Connect a client device to a host session via PIN or token. */
    public function join(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'pin' => ['nullable', 'string'],
            'token' => ['nullable', 'string'],
            'endpoint_id' => ['required', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/i'],
            'name' => ['nullable', 'string', 'max:100'],
            'device_name' => ['nullable', 'string', 'max:100'],
            'ca_pubkey' => ['nullable', 'string', 'size:64', 'regex:/^[0-9a-f]{64}$/i'],
        ]);

        $pinOrToken = $validated['pin'] ?? $validated['token'] ?? null;
        if (! $pinOrToken) {
            return response()->json(['error' => 'A 6-digit PIN or session token is required.'], 422);
        }

        try {
            $session = $this->pairingService->joinSession($pinOrToken, [
                'endpoint_id' => $validated['endpoint_id'],
                'name' => $validated['name'] ?? $validated['device_name'] ?? null,
                'ca_pubkey' => $validated['ca_pubkey'] ?? null,
            ]);

            return response()->json($session);
        } catch (InvalidArgumentException $e) {
            return response()->json(['error' => $e->getMessage()], 422);
        } catch (RuntimeException $e) {
            return response()->json(['error' => $e->getMessage()], 400);
        } catch (Throwable $e) {
            return response()->json(['error' => 'Gagal menghubungkan pairing: '.$e->getMessage()], 500);
        }
    }

    /** Host approves or rejects a client's pairing request. */
    public function confirm(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'token' => ['required', 'string'],
            'approved' => ['required', 'boolean'],
        ]);

        try {
            $session = $this->pairingService->confirmSession($validated['token'], (bool) $validated['approved']);

            return response()->json($session);
        } catch (InvalidArgumentException $e) {
            return response()->json(['error' => $e->getMessage()], 404);
        } catch (RuntimeException $e) {
            return response()->json(['error' => $e->getMessage()], 400);
        } catch (Throwable $e) {
            return response()->json(['error' => 'Gagal memproses konfirmasi pairing: '.$e->getMessage()], 500);
        }
    }

    /** Cancel the active pairing session. */
    public function cancel(Request $request): JsonResponse
    {
        $token = $request->input('token');
        if (! $token) {
            return response()->json(['error' => 'Session token is required.'], 422);
        }

        $this->pairingService->cancelSession((string) $token);

        return response()->json(['ok' => true]);
    }

    /** LAN neighbours from the p2pd mDNS daemon. */
    public function lanNeighbors(): JsonResponse
    {
        try {
            $neighbors = $this->pairingService->getLanNeighbors();

            return response()->json(['neighbors' => $neighbors]);
        } catch (Throwable $e) {
            return response()->json(['error' => 'Gagal mengambil tetangga LAN: '.$e->getMessage()], 500);
        }
    }
}
