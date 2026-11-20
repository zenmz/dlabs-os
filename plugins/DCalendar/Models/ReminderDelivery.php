<?php

namespace App\Plugins\DCalendar\Models;

use Illuminate\Database\Eloquent\Model;

class ReminderDelivery extends Model
{
    protected $table = 'dcalendar_reminder_deliveries';

    protected $fillable = ['event_id', 'occurrence_start', 'offset_minutes', 'due_at', 'delivered_at', 'dismissed_at'];

    protected function casts(): array
    {
        return [
            'due_at' => 'immutable_datetime',
            'delivered_at' => 'immutable_datetime',
            'dismissed_at' => 'immutable_datetime',
        ];
    }
}
