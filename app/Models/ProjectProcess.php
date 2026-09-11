<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\BelongsTo;

class ProjectProcess extends Model
{
    protected $fillable = [
        'project_id',
        'name',
        'command',
        'port',
        'directory',
        'environment',
        'enabled',
        'autostart',
        'autorestart',
        'priority',
        'startsecs',
        'startretries',
        'stopsignal',
        'stopwaitsecs',
        'numprocs',
        'user',
        'is_external',
        'external_conf_path',
        'external_program_name',
    ];

    protected function casts(): array
    {
        return [
            'environment' => 'array',
            'enabled' => 'boolean',
            'autostart' => 'boolean',
            'autorestart' => 'boolean',
            'priority' => 'integer',
            'port' => 'integer',
            'startsecs' => 'integer',
            'startretries' => 'integer',
            'stopwaitsecs' => 'integer',
            'numprocs' => 'integer',
            'is_external' => 'boolean',
        ];
    }

    public function project(): BelongsTo
    {
        return $this->belongsTo(Project::class);
    }
}
