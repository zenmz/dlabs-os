<?php

namespace App\Marketplace\Store\Models;

use Illuminate\Database\Eloquent\Model;

/** Baris `dmarket_merchant_follows` — penjual yang feed-nya diikuti node ini. */
class FollowedMerchant extends Model
{
    protected $table = 'dmarket_merchant_follows';

    protected $primaryKey = 'endpoint_id';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $guarded = [];
}
