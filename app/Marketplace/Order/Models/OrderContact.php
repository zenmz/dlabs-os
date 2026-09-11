<?php

namespace App\Marketplace\Order\Models;

use App\Marketplace\Order\ShippingContact;
use Illuminate\Database\Eloquent\Model;

/** Baris `dmarket_order_contacts` — lihat migration-nya untuk aturan PII & retensi. */
class OrderContact extends Model
{
    protected $table = 'dmarket_order_contacts';

    protected $guarded = [];

    protected function casts(): array
    {
        return ['address_lines' => 'array'];
    }

    public function toContact(): ShippingContact
    {
        return new ShippingContact(
            recipientName: (string) $this->recipient_name,
            phone: (string) $this->phone,
            addressLines: (array) $this->address_lines,
            postalCode: $this->postal_code,
            notes: $this->notes,
        );
    }
}
