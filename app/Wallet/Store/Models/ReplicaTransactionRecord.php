<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Body block yang didengar. `position` disimpan karena `transactions_root`
 * adalah Merkle atas daftar TERURUT — urutan adalah bagian dari komitmen, dan
 * urutan baris di tabel tidak.
 */
class ReplicaTransactionRecord extends Model
{
    protected $table = 'dwallet_replica_transactions';

    public $timestamps = false;

    protected $fillable = ['block_hash', 'tx_id', 'position', 'payload'];

    protected function casts(): array
    {
        return ['payload' => 'array', 'position' => 'integer'];
    }
}
