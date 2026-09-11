<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

class FreezeRequestRecord extends Model
{
    public const string STATUS_APPLIED = 'applied';

    public const string STATUS_LIFTED = 'lifted';

    protected $table = 'dwallet_freeze_requests';

    protected $primaryKey = 'request_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = [
        'request_id', 'account_id', 'initiated_by', 'guardian_member_id',
        'status', 'reason', 'payload', 'authorizing_signature', 'requested_at',
    ];

    protected function casts(): array
    {
        return ['payload' => 'array', 'requested_at' => 'integer'];
    }
}
