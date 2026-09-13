<?php

namespace App\Plugins\DNode\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Endpoint yang kirimannya dipasang tanpa ditanya lebih dulu.
 *
 * Mati secara bawaan dan hanya bisa dinyalakan dari mesin ini sendiri — frame yang
 * masuk tak pernah bisa menambah barisnya. Ada karena node tanpa layar (VPS, container)
 * tak punya siapa pun untuk mengklik: tanpa jalur ini, node yang rusak hanya bisa
 * diperbaiki dengan membuka desktopnya sendiri.
 */
class AutoSender extends Model
{
    protected $table = 'dnode_auto_senders';

    protected $fillable = ['endpoint_id', 'label', 'enabled_at'];

    protected function casts(): array
    {
        return ['enabled_at' => 'datetime'];
    }

    public static function allows(string $endpointId): bool
    {
        return static::query()->where('endpoint_id', $endpointId)->exists();
    }
}
