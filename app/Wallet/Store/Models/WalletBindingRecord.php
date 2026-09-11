<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

class WalletBindingRecord extends Model
{
    protected $table = 'dwallet_bindings';

    protected $primaryKey = 'binding_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'binding_id', 'account_id', 'member_id', 'pool_id', 'wallet_master_pubkey',
        'active_spend_pubkey', 'key_version', 'recovery_policy_ref', 'status',
        'payload', 'issuer_signature', 'effective_sequence', 'published_at',
    ];

    protected function casts(): array
    {
        return ['payload' => 'array', 'key_version' => 'integer', 'effective_sequence' => 'integer'];
    }
}
