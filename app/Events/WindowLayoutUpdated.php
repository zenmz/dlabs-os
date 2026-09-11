<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan setiap kali Setting `window_layout` di-commit lewat WindowLayoutController::update()
 * (buka/tutup/fokus/minimize/drag/resize selesai) — dipakai tab/desktop browser LAIN untuk sinkron
 * realtime tanpa perlu refresh manual (lihat windowStore.js applyServerState + realtimeSync.js).
 * ShouldBroadcastNow (bukan ShouldBroadcast) supaya tak bergantung queue worker jalan — latensi
 * broadcast langsung, bukan nunggu giliran job diproses.
 * Channel PUBLIK (bukan private) — project ini single-user/no-auth (lihat CLAUDE.md), tak ada
 * identitas user untuk private channel auth.
 */
class WindowLayoutUpdated implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(
        public array $layout,
        /** windowUid/clientId tab pengirim — dipantulkan mentah, dipakai penerima untuk mengabaikan gemanya sendiri. */
        public ?string $originId = null,
    ) {}

    public function broadcastOn(): array
    {
        return [new Channel('window-layout')];
    }

    public function broadcastAs(): string
    {
        return 'window-layout.updated';
    }

    public function broadcastWith(): array
    {
        return [...$this->layout, 'originId' => $this->originId];
    }
}
