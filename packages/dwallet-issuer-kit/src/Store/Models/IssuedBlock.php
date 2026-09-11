<?php

namespace DLabs\DWalletIssuerKit\Store\Models;

use Illuminate\Database\Eloquent\Model;

class IssuedBlock extends Model
{
    protected $table = 'dwallet_blocks';

    protected $primaryKey = 'block_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = ['block_hash', 'issuer_id', 'ledger_epoch', 'sequence', 'prev_block_hash', 'header', 'issuer_signature', 'created_at', 'published_at'];

    protected function casts(): array
    {
        return ['header' => 'array', 'ledger_epoch' => 'integer', 'sequence' => 'integer', 'created_at' => 'integer', 'published_at' => 'integer'];
    }
}
