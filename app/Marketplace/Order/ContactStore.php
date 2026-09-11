<?php

namespace App\Marketplace\Order;

use App\Marketplace\Order\Models\OrderContact;

/**
 * Simpanan kontak pengiriman — satu-satunya tempat PII pesanan hidup.
 *
 * Sengaja punya kelas sendiri (bukan dipakai lewat model langsung) supaya "siapa
 * yang menyentuh alamat" bisa dilacak dari satu titik, dan supaya purge tak pernah
 * jadi urusan pemanggil yang mungkin lupa.
 */
final class ContactStore
{
    public function put(string $orderId, string $role, ShippingContact $contact, int $now): OrderContact
    {
        return OrderContact::query()->updateOrCreate(
            ['order_id' => $orderId, 'role' => $role],
            [
                'recipient_name' => $contact->recipientName,
                'phone' => $contact->phone,
                'address_lines' => array_values($contact->addressLines),
                'postal_code' => $contact->postalCode,
                'notes' => $contact->notes,
                'contact_hash' => $contact->contactHash(),
                'received_at' => $now,
            ],
        );
    }

    public function find(string $orderId, string $role): ?OrderContact
    {
        return OrderContact::query()->where('order_id', $orderId)->where('role', $role)->first();
    }

    /** Mulai hitung mundur retensi — dipanggil saat pesanan mencapai ujungnya. */
    public function schedulePurge(string $orderId, int $terminalAt): int
    {
        return OrderContact::query()
            ->where('order_id', $orderId)
            ->update(['purge_after' => ContactRetention::purgeAfter($terminalAt)]);
    }

    /** @return array<int, array{order_id: string, role: string, purge_after: int}> yang SUDAH lewat masa simpan */
    public function due(int $now): array
    {
        return OrderContact::query()
            ->whereNotNull('purge_after')
            ->where('purge_after', '<=', $now)
            ->get(['order_id', 'role', 'purge_after'])
            ->map(fn (OrderContact $row) => [
                'order_id' => $row->order_id, 'role' => $row->role, 'purge_after' => (int) $row->purge_after,
            ])
            ->all();
    }

    /**
     * Hapus PII yang sudah lewat masa simpan. `contact_hash` di objek `Shipment`
     * TIDAK ikut hilang — sengketa lama tetap bisa dibuktikan tanpa alamatnya masih
     * tersimpan di sini.
     */
    public function purgeExpired(int $now): int
    {
        return OrderContact::query()
            ->whereNotNull('purge_after')
            ->where('purge_after', '<=', $now)
            ->delete();
    }

    /** Hapus paksa satu pesanan (permintaan pemilik data, tak menunggu masa simpan habis). */
    public function purgeOrder(string $orderId): int
    {
        return OrderContact::query()->where('order_id', $orderId)->delete();
    }
}
