<?php

namespace App\Plugins\DCalendar\Models;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Database\Eloquent\Relations\HasMany;
use Illuminate\Support\Str;

class Event extends Model
{
    protected $table = 'dcalendar_events';

    protected $fillable = [
        'title', 'notes', 'location', 'all_day', 'starts_at', 'ends_at', 'start_date', 'end_date', 'tzid', 'rrule',
        'show_as', 'visibility', 'project_provider', 'project_uid', 'project_creator', 'ics_uid',
    ];

    protected function casts(): array
    {
        return [
            'all_day' => 'boolean',
            'starts_at' => 'immutable_datetime',
            'ends_at' => 'immutable_datetime',
            'start_date' => 'immutable_date',
            'end_date' => 'immutable_date',
        ];
    }

    protected static function booted(): void
    {
        static::creating(function (Event $event) {
            $event->uuid ??= (string) Str::uuid();
        });
    }

    public function exceptions(): HasMany
    {
        return $this->hasMany(EventException::class, 'event_id');
    }

    public function reminders(): HasMany
    {
        return $this->hasMany(Reminder::class, 'event_id');
    }

    public function projectRef(): ?array
    {
        if ($this->visibility !== 'shared' || $this->project_uid === null) {
            return null;
        }

        return ['provider' => $this->project_provider, 'uid' => $this->project_uid, 'creator' => $this->project_creator];
    }
}
