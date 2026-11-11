<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Support\Str;

class WorkspaceActivity extends Model
{
    use HasFactory;

    protected $table = 'workspace_activities';

    protected $fillable = [
        'uuid',
        'activity_type',
        'entity_type',
        'entity_id',
        'entity_uuid',
        'actor_type',
        'actor_name',
        'actor_endpoint_id',
        'summary',
        'details',
        'severity',
    ];

    protected $casts = [
        'details' => 'array',
    ];

    protected static function booted(): void
    {
        static::creating(function (WorkspaceActivity $activity) {
            if (empty($activity->uuid)) {
                $activity->uuid = (string) Str::uuid();
            }
        });
    }

    public function isAgent(): bool
    {
        return $this->actor_type === 'agent';
    }

    public function isUser(): bool
    {
        return $this->actor_type === 'user';
    }

    public function isSystem(): bool
    {
        return $this->actor_type === 'system';
    }

    /**
     * Varian visual yang dipetakan ke komponen atom Timeline.svelte (@dlabsos/ui).
     */
    public function timelineVariant(): string
    {
        if ($this->severity === 'success' || str_ends_with($this->activity_type, '_completed')) {
            return 'success';
        }

        if ($this->severity === 'error' || str_ends_with($this->activity_type, '_failed')) {
            return 'danger';
        }

        if ($this->severity === 'warning' || str_ends_with($this->activity_type, '_paused')) {
            return 'muted';
        }

        return 'default';
    }

    /**
     * Emoji representasi jenis entitas aktivitas.
     */
    public function icon(): string
    {
        return match ($this->entity_type) {
            'workflow' => '⚡',
            'task' => '📋',
            'artifact' => '📦',
            'p2p' => '🌐',
            default => '📌',
        };
    }
}
