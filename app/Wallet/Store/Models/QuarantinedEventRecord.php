<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Event yang tiba sebelum induknya.
 *
 * Dikarantina, **bukan ditolak**: block yang `prev_block_hash`-nya belum kita
 * punya bukan block yang cacat — ia block yang datang duluan, dan di jaringan
 * gossip itu keadaan yang normal, bukan pengecualian. Menolaknya berarti node
 * yang menyusul lewat catch-up membuang separuh chain dan menyimpulkan
 * ledger-nya bolong.
 */
class QuarantinedEventRecord extends Model
{
    protected $table = 'dwallet_replica_quarantine';

    protected $primaryKey = 'event_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = [
        'event_hash', 'feed_id', 'kind', 'waiting_for', 'reason', 'envelope', 'received_at', 'attempts',
    ];

    protected function casts(): array
    {
        return ['envelope' => 'array', 'received_at' => 'integer', 'attempts' => 'integer'];
    }
}
