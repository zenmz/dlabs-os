<?php

namespace App\Plugins\DCalendar\Models;

use Illuminate\Database\Eloquent\Model;

class Reminder extends Model
{
    public $timestamps = false;

    protected $table = 'dcalendar_reminders';

    protected $fillable = ['event_id', 'offset_minutes'];
}
