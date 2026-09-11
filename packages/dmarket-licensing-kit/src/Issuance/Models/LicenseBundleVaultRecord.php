<?php

namespace DLabs\DMarketLicensingKit\Issuance\Models;

use Illuminate\Database\Eloquent\Model;

/** LicensePayload privat (App\Licensing\License\LicensePayload::toArray()) milik node ini sendiri. */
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
