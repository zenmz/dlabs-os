<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

class NoticeChannelRecord extends Model
{
    protected $table = 'dwallet_notice_channels';

    protected $primaryKey = 'channel_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = ['channel_id', 'account_id', 'channel_type', 'destination_ref', 'registered_at', 'registration_signature'];

    protected function casts(): array
    {
        return ['registered_at' => 'integer'];
    }
}
