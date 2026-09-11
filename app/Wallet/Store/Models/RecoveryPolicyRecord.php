<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

class RecoveryPolicyRecord extends Model
{
    protected $table = 'dwallet_recovery_policies';

    protected $primaryKey = 'policy_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'policy_id', 'account_id', 'version', 'recovery_key_enrolled',
        'guardian_quorum', 'payload', 'member_signature', 'issuer_signature',
    ];

    protected function casts(): array
    {
        return [
            'payload' => 'array',
            'version' => 'integer',
            'recovery_key_enrolled' => 'boolean',
            'guardian_quorum' => 'integer',
        ];
    }
}
