<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/**
 * Dipancarkan tiap kali `EntitlementCacheUpdater::recompute()` benar-benar
 * MENGUBAH keadaan sebuah entitlement — bukan tiap kali ia dipanggil. Recompute
 * dijalankan ulang untuk setiap event yang masuk, jadi memancarkan tanpa syarat
 * akan membanjiri browser dengan kabar "tak ada yang berubah".
 *
 * Ini yang membuat `ctx.license.onChange` akhirnya jadi push sungguhan: sebelum
 * ini ia hanya menyala kalau ada kode lain yang kebetulan memanggil `refresh()`,
 * jadi lisensi yang tiba lewat mailbox tak pernah terlihat sampai user menekan
 * tombol refresh sendiri.
 *
 * `ShouldBroadcastNow` mengikuti WindowLayoutUpdated: tak bergantung queue
 * worker jalan. Channel PUBLIK — project single-user/no-auth (CLAUDE.md).
 */
class EntitlementChanged implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(
        public string $productId,
        public string $licenseId,
        public string $state,
    ) {}

    public function broadcastOn(): array
    {
        return [new Channel('licenses')];
    }

    public function broadcastAs(): string
    {
        return 'license.entitlement-changed';
    }

    public function broadcastWith(): array
    {
        return [
            'product_id' => $this->productId,
            'license_id' => $this->licenseId,
            'state' => $this->state,
        ];
    }
}
