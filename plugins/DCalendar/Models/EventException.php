<?php

namespace App\Plugins\DCalendar\Models;

use Illuminate\Database\Eloquent\Model;

class EventException extends Model
{
    protected $table = 'dcalendar_event_exceptions';

    protected $fillable = [
        'event_id', 'original_start', 'cancelled', 'title', 'notes', 'location', 'starts_at', 'ends_at', 'start_date', 'end_date',
    ];

    protected function casts(): array
    {
        return [
            'cancelled' => 'boolean',
            'starts_at' => 'immutable_datetime',
            'ends_at' => 'immutable_datetime',
            'start_date' => 'immutable_date',
            'end_date' => 'immutable_date',
        ];
    }
}
