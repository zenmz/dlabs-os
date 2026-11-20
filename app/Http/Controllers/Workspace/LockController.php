<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Services\LockService;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Validation\ValidationException;

/** Workspace screen lock (PIN): UX lock, not real auth; the PIN hash never reaches the client and `verify` is throttled. */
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

        // If a PIN is already active, changing it requires the correct current PIN.
        if ($this->lock->isEnabled() && ! $this->lock->verify($validated['current'] ?? '')) {
            throw ValidationException::withMessages(['current' => 'Current PIN is incorrect.']);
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
            throw ValidationException::withMessages(['current' => 'Current PIN is incorrect.']);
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

    /** Fire-and-forget from lockStore.js on every `locked` change; the "user at desktop" signal for P2pService::isAway(). */
    public function updatePresence(Request $request, P2pService $p2p): JsonResponse
    {
        $validated = $request->validate([
            'state' => ['required', 'string', 'in:locked,unlocked'],
        ]);

        $p2p->setPresenceState($validated['state']);

        return response()->json(['ok' => true]);
    }
}
