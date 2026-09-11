<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\LockService;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Validation\ValidationException;

/**
 * Kunci layar (PIN) workspace — kunci layar UX ala macOS, bukan auth sungguhan
 * (lihat catatan di App\Services\LockService). Hash PIN TIDAK PERNAH dikirim ke
 * client; endpoint `verify` di-throttle di rute untuk menahan brute-force PIN
 * pendek.
 */
class LockController extends Controller
{
    public function __construct(private readonly LockService $lock) {}

    public function status(): JsonResponse
    {
        $enabled = $this->lock->isEnabled();

        return response()->json([
            'enabled' => $enabled,
            'idleMinutes' => $this->lock->idleMinutes(),
            'length' => $enabled ? $this->lock->pinLength() : null,
        ]);
    }

    public function setPin(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'pin' => ['required', 'string', 'regex:/^\d{4,6}$/'],
            'current' => ['nullable', 'string'],
        ]);

        // Kalau PIN sudah aktif, ubah wajib menyertakan PIN lama yang benar.
        if ($this->lock->isEnabled() && ! $this->lock->verify($validated['current'] ?? '')) {
            throw ValidationException::withMessages(['current' => 'PIN saat ini salah.']);
        }

        $this->lock->setPin($validated['pin']);

        return response()->json(['enabled' => true]);
    }

    public function verify(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'pin' => ['required', 'string'],
        ]);

        return response()->json(['ok' => $this->lock->verify($validated['pin'])]);
    }

    public function disablePin(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'current' => ['required', 'string'],
        ]);

        if (! $this->lock->verify($validated['current'])) {
            throw ValidationException::withMessages(['current' => 'PIN saat ini salah.']);
        }

        $this->lock->disable();

        return response()->json(['enabled' => false]);
    }

    public function updateIdle(Request $request): JsonResponse
    {
        $validated = $request->validate([
            'idleMinutes' => ['required', 'integer', 'min:0', 'max:120'],
        ]);

        $this->lock->setIdleMinutes($validated['idleMinutes']);

        return response()->json(['idleMinutes' => $validated['idleMinutes']]);
    }

    /** Fire-and-forget dari lockStore.js tiap `locked` berubah — satu-satunya sinyal
     * "user di depan desktop" yang kita punya, dipakai proxy AI HUMAN→AI (P2pService::isAway()). */
    public function updatePresence(Request $request, P2pService $p2p): JsonResponse
    {
        $validated = $request->validate([
            'state' => ['required', 'string', 'in:locked,unlocked'],
        ]);

        $p2p->setPresenceState($validated['state']);

        return response()->json(['ok' => true]);
    }
}
