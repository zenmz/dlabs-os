<?php

namespace App\Events;

use Illuminate\Broadcasting\Channel;
use Illuminate\Broadcasting\InteractsWithSockets;
use Illuminate\Contracts\Broadcasting\ShouldBroadcastNow;
use Illuminate\Foundation\Events\Dispatchable;

/**
 * Ada frame order yang berhasil diproses dari mailbox — daftar order di layar
 * kemungkinan sudah basi.
 *
 * SENGAJA kasar: tak membawa order_id atau status, cuma "ada yang bergerak".
 * Frontend menjawabnya dengan memuat ulang daftarnya sendiri, jadi keputusan
 * apa pun tetap datang dari server. Membawa detail di sini berarti menyalin
 * bentuk record ke dalam payload broadcast, dan tiap perubahan bentuk itu jadi
 * dua tempat yang harus ikut berubah.
 *
 * Tanpa ini, order yang masuk lewat mailbox (diterima/dibayar/disetujui penjual)
 * baru terlihat setelah user menekan refresh sendiri — persis keluhan
 * `dmarket-list-auto-update`.
 */
class OrderInboxChanged implements ShouldBroadcastNow
{
    use Dispatchable, InteractsWithSockets;

    public function __construct(public string $msgType) {}

    public function broadcastOn(): array
    {
        return [new Channel('dmarket-orders')];
    }

    public function broadcastAs(): string
    {
        return 'dmarket.order-inbox-changed';
    }

    public function broadcastWith(): array
    {
        return ['msg_type' => $this->msgType];
    }
}
