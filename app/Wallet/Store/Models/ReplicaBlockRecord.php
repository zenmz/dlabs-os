<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Satu block yang DIDENGAR node ini (bukan yang diterbitkannya).
 *
 * Tak ada unique atas `(issuer_id, ledger_epoch, sequence)` — dua baris dengan
 * kunci itu sama persis adalah fork, dan fork di sisi penerima adalah **data**,
 * bukan galat. Yang memutuskan mana yang canonical adalah `ForkChoice`, dan
 * jawabannya bisa "tak satu pun".
 */
class ReplicaBlockRecord extends Model
{
    protected $table = 'dwallet_replica_blocks';

    protected $primaryKey = 'block_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = [
        'block_hash', 'pool_id', 'issuer_id', 'ledger_epoch', 'sequence',
        'prev_block_hash', 'header', 'issuer_signature', 'received_at',
    ];

    protected function casts(): array
    {
        return [
            'header' => 'array',
            'ledger_epoch' => 'integer',
            'sequence' => 'integer',
            'received_at' => 'integer',
        ];
    }
}
