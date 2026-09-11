<?php

namespace App\Marketplace\Order;

use App\Licensing\Canonical;

/**
 * Alamat & kontak penerima — **data pribadi paling berbahaya yang pernah masuk
 * sistem ini** (52-marketplace/10-fulfillment-and-disputes.md §3).
 *
 * Karena itu ia SENGAJA bukan `SignedStruct`: struct signed di klaster ini adalah
 * hal-hal yang dirancang untuk beredar & dirujuk, dan alamat tak boleh punya bentuk
 * yang nyaman untuk itu. Yang beredar hanya `contactHash()` — komitmen yang membuat
 * sengketa "dikirim ke alamat salah" tetap bisa dibuktikan tanpa menyebarkan
 * alamatnya.
 *
 * Objek ini hanya berjalan lewat mailbox terenkripsi 1:1, hanya sesudah `Accepted`,
 * dan disimpan lokal dengan masa retensi (lihat `ContactRetention`).
 */
final readonly class ShippingContact
{
    /** @param  string[]  $addressLines */
    public function __construct(
        public string $recipientName,
        public string $phone,
        public array $addressLines,
        public ?string $postalCode = null,
        public ?string $notes = null,
    ) {}

    /**
     * Komitmen atas isi kontak. Dipakai `Shipment::$contactHash` — satu-satunya
     * bentuk kontak yang boleh menempel di objek bertanda tangan.
     */
    public function contactHash(): string
    {
        return Canonical::sha256Hex(Canonical::encode($this->toArray()));
    }

    public function toArray(): array
    {
        return [
            'recipient_name' => $this->recipientName,
            'phone' => $this->phone,
            'address_lines' => array_values($this->addressLines),
            'postal_code' => $this->postalCode,
            'notes' => $this->notes,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            recipientName: (string) $data['recipient_name'],
            phone: (string) $data['phone'],
            addressLines: array_values((array) $data['address_lines']),
            postalCode: $data['postal_code'] ?? null,
            notes: $data['notes'] ?? null,
        );
    }
}
