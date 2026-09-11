<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

class SecondFactorDeviceRecord extends Model
{
    protected $table = 'dwallet_second_factor_devices';

    protected $primaryKey = 'device_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = ['device_id', 'account_id', 'public_key', 'registered_at', 'registration_signature'];

    protected function casts(): array
    {
        return ['registered_at' => 'integer'];
    }
}
