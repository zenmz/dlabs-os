<?php

namespace App\Licensing\Runtime;

use Illuminate\Database\Eloquent\Model;

/** One day of core-gate readiness observation (`license_gate_snapshots`). */
class GateSnapshot extends Model
{
    protected $table = 'license_gate_snapshots';

    protected $fillable = [
        'observed_on', 'core_status', 'core_allowed', 'trials', 'clock_suspicious',
        'stale', 'forked', 'would_block_count', 'would_block_slugs',
    ];

    protected $casts = [
        'observed_on' => 'date',
        'core_allowed' => 'boolean',
        'trials' => 'array',
        'clock_suspicious' => 'boolean',
        'stale' => 'boolean',
        'forked' => 'boolean',
        'would_block_count' => 'integer',
        'would_block_slugs' => 'array',
    ];

    /** Healthy = no clock/stale/fork signal and every running trial alive; `core_allowed` is deliberately not required. */
    public function isHealthy(): bool
    {
        if ($this->clock_suspicious || $this->stale || $this->forked) {
            return false;
        }

        foreach ($this->trials ?? [] as $trial) {
            if (($trial['days_left'] ?? null) === null) {
                return false;
            }
        }

        return true;
    }
}
