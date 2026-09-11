<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Epoch kunci directory yang pernah kita dengar. `epoch_key` terisi hanya kalau
 * amplop untuk kunci identitas KITA ada di dalamnya.
 *
 * Barisnya tetap ditulis walau kuncinya tak bisa dibuka — histori epoch adalah
 * informasi yang berguna ("aku memang bukan penerima epoch 4"), dan
 * ketiadaannya tak bisa dibedakan dari event yang hilang di jaringan.
 */
class DirectoryKeyEpochRecord extends Model
{
    protected $table = 'dwallet_directory_key_epochs';

    public $timestamps = false;

    protected $fillable = ['pool_id', 'epoch', 'issuer_id', 'payload', 'issuer_signature', 'epoch_key', 'received_at'];

    protected function casts(): array
    {
        return ['payload' => 'array', 'epoch' => 'integer', 'received_at' => 'integer'];
    }

    public function readable(): bool
    {
        return $this->epoch_key !== null;
    }
}
