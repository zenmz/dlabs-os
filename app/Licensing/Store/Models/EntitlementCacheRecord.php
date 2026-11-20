<?php

namespace App\Licensing\Store\Models;

use Illuminate\Database\Eloquent\Model;

/** Materialized view of `LicenseFold::fold()`; not a source of truth, rebuildable. */
class EntitlementCacheRecord extends Model
{
    protected $table = 'license_entitlement_cache';

    protected $primaryKey = 'license_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'license_id', 'product_id', 'node_pubkey', 'kind',
        'state', 'effective_expiry', 'reason_code',
    ];
}
