<?php

namespace App\Licensing\Runtime;

use Illuminate\Database\Eloquent\Model;

/**
 * Satu hari pengamatan kesiapan gerbang core (`license_gate_snapshots`).
 *
 * Ditulis `GateReadiness::snapshotToday()` — bukan oleh scheduler. Repo ini
 * sengaja tak punya cron (lihat alasan yang sama di `OrderStatus::Expired`),
 * jadi jejaknya lahir dari pemakaian: tiap kali desktop boot dan kernel
 * menanyakan `/api/licenses/status`.
 */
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

    /**
     * Hari ini "sehat" kalau tak ada tanda yang membuat pengarmiran berbahaya:
     * jam tak mencurigakan, forest tak stale/forked, dan semua masa coba yang
     * berjalan masih hidup. Sengaja TIDAK menuntut `core_allowed` — selama
     * gerbang mati, core memang belum punya entitlement maupun trial, dan
     * menuntutnya berarti tak akan pernah ada satu hari pun yang sehat.
     */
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
