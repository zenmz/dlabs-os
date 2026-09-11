<?php

namespace DLabs\DWalletIssuerKit\Store\Models;

use Illuminate\Database\Eloquent\Model;

class IssuedTransaction extends Model
{
    protected $table = 'dwallet_ledger_transactions';

    protected $primaryKey = 'tx_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = ['tx_id', 'block_hash', 'intent_ref', 'action', 'subject_account_id', 'account_seq', 'position', 'payload'];

    protected function casts(): array
    {
        return ['payload' => 'array', 'account_seq' => 'integer', 'position' => 'integer'];
    }
}
