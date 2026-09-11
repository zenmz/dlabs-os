<?php

namespace App\Commerce\Order;

use App\Services\P2pService;
use RuntimeException;

/**
 * Pengiriman pesan order lewat mailbox terenkripsi kernel — dipakai BERSAMA
 * protokol bersama dan tiap vertikal, supaya aturan "hanya kirim ke kontak
 * dikenal" hidup di satu tempat saja.
 *
 * Kalau tiap vertikal mengirim sendiri-sendiri, gerbang kontak itu akan
 * terduplikasi dan cepat atau lambat ada satu jalur yang lupa memasangnya.
 */
final class OrderMessenger
{
    public function __construct(private readonly P2pService $p2p) {}

    public function send(string $recipientEndpointId, string $msgType, string $orderId, array $payload): void
    {
        $this->assertKnownContact($recipientEndpointId);
        $this->p2p->mailboxSend($recipientEndpointId, OrderTopic::APP, $msgType, "{$orderId}:{$msgType}", $payload);
    }

    public function sendStatusNotice(string $recipientEndpointId, string $orderId, OrderStatus $status, string $reasonCode, int $now): void
    {
        $this->send($recipientEndpointId, 'order-status', $orderId, [
            'order_id' => $orderId, 'status' => $status->value, 'reason_code' => $reasonCode, 'at' => $now,
        ]);
    }

    public function assertKnownContact(string $endpointId): void
    {
        $known = collect($this->p2p->listContacts())->contains(fn (array $c) => ($c['endpoint_id'] ?? null) === $endpointId);
        if (! $known) {
            throw new RuntimeException("Recipient {$endpointId} belum jadi kontak dikenal — tambah kontak dulu sebelum kirim order.");
        }
    }
}
