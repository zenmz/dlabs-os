<?php

namespace App\Commerce\Order;

use RuntimeException;

/**
 * Validator transisi status order, murni tanpa I/O (35-order-protocol.md
 * §"Order state machine"). `Approved` idempoten ditegakkan di service pemanggil
 * (bukan di sini) — di sini `Approved→Approved` memang TIDAK legal transisi baru,
 * pemanggil wajib cek status existing dulu.
 *
 * Peta transisi dipilih per
 * `OrderVertical`: bagian bersama berhenti di `payment_reported`, dan hanya
 * vertikal lisensi yang punya jalan ke `approved`/`delivered`. Itulah yang
 * membuat "order barang fisik tak bisa memicu penerbitan lisensi" jadi properti
 * struktural — bukan janji yang dijaga kedisiplinan pemanggil.
 */
final class OrderStateMachine
{
    /** Dipakai SEMUA vertikal — negosiasi sampai pembayaran dilaporkan. */
    private const array SHARED = [
        'submitted' => ['accepted', 'rejected', 'cancelled'],
        'accepted' => ['payment_reported', 'expired'],
        'payment_reported' => ['payment_problem'],
        'payment_problem' => ['payment_reported'],
    ];

    /** Tambahan khas vertikal — ujung transaksi. */
    private const array TERMINAL = [
        'license' => [
            'payment_reported' => ['approved'],
            'approved' => ['delivered'],
        ],
        // Marketplace (M3): ujungnya bukan entitlement melainkan bukti serah-terima.
        // `disputed` sengaja BUNTU — sistem tak pernah "memenangkan" siapa pun, dan
        // sengketa yang tak disepakati memang tetap terbuka sebagai sinyal reputasi
        // (52-marketplace/10-fulfillment-and-disputes.md §4). `received → disputed`
        // ada karena barang bisa sampai tapi tak sesuai.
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
                "Transisi order tak legal utk vertikal {$this->vertical->value}: {$from->value} -> {$to->value}."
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
