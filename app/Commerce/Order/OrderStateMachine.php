<?php

namespace App\Commerce\Order;

use RuntimeException;

/** Pure order status transition validator; the transition map is chosen per `OrderVertical`. */
final class OrderStateMachine
{
    private const array SHARED = [
        'submitted' => ['accepted', 'rejected', 'cancelled'],
        'accepted' => ['payment_reported', 'expired'],
        'payment_reported' => ['payment_problem'],
        'payment_problem' => ['payment_reported'],
    ];

    private const array TERMINAL = [
        'license' => [
            'payment_reported' => ['approved'],
            'approved' => ['delivered'],
        ],
        // `disputed` is deliberately a dead end: the system never picks a winner.
        'marketplace' => [
            'payment_reported' => ['shipped'],
            'shipped' => ['received', 'disputed'],
            'received' => ['disputed'],
        ],
    ];

    public function __construct(private readonly OrderVertical $vertical) {}

    public static function for(OrderVertical $vertical): self
    {
        return new self($vertical);
    }

    public function allows(OrderStatus $from, OrderStatus $to): bool
    {
        return in_array($to->value, $this->transitionsFrom($from), true);
    }

    public function assertAllows(OrderStatus $from, OrderStatus $to): void
    {
        if (! $this->allows($from, $to)) {
            throw new RuntimeException(
                "Illegal order transition for vertical {$this->vertical->value}: {$from->value} -> {$to->value}."
            );
        }
    }

    /** @return string[] */
    private function transitionsFrom(OrderStatus $from): array
    {
        return [
            ...(self::SHARED[$from->value] ?? []),
            ...(self::TERMINAL[$this->vertical->value][$from->value] ?? []),
        ];
    }
}
