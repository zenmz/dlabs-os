<?php

namespace App\Licensing\Runtime\Trial;

use Illuminate\Database\Eloquent\Model;

/** Local trial record for one product; clock rollback relies on the `last_seen_wall_clock` high-water mark (no monotonic column, `hrtime()` is per-process). */
class TrialRecord extends Model
{
    protected $table = 'license_trials';

    protected $primaryKey = 'product_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'product_id', 'node_pubkey', 'started_at', 'expires_at',
        'last_seen_wall_clock', 'mac',
    ];

    protected $casts = [
        'started_at' => 'integer',
        'expires_at' => 'integer',
        'last_seen_wall_clock' => 'integer',
    ];
}
