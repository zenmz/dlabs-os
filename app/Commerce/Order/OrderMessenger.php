<?php

namespace App\Commerce\Order;

use App\Services\P2pService;
use RuntimeException;

/** Single send path for all verticals so the known-contact gate lives in one place. */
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
            throw new RuntimeException("Recipient {$endpointId} is not a known contact; add the contact before sending an order.");
        }
    }
}
