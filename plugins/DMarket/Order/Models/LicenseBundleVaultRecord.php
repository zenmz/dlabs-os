<?php

namespace App\Plugins\DMarket\Order\Models;

use Illuminate\Database\Eloquent\Model;

/** This node's own private LicensePayload (`LicensePayload::toArray()`). */
class LicenseBundleVaultRecord extends Model
{
    protected $table = 'license_bundle_vault';

    protected $primaryKey = 'license_commitment';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'license_commitment', 'license_id', 'payload',
    ];

    protected function casts(): array
    {
        return [
            'payload' => 'array',
        ];
    }
}
