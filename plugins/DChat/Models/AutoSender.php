<?php

namespace App\Plugins\DChat\Models;

use Illuminate\Database\Eloquent\Model;

/** Endpoint whose transfers are installed without asking; off by default, enabled only from this machine (headless nodes have nobody to click). */
class AutoSender extends Model
{
    protected $table = 'dchat_auto_senders';

    protected $fillable = ['endpoint_id', 'label', 'enabled_at'];

    protected function casts(): array
    {
        return ['enabled_at' => 'datetime'];
    }

    public static function allows(string $endpointId): bool
    {
        return static::query()->where('endpoint_id', $endpointId)->exists();
    }
}
