<?php

namespace App\Plugins\DCalendar\Models;

use App\AgentMesh\ProjectRef;
use Illuminate\Database\Eloquent\Model;

class Proposal extends Model
{
    protected $table = 'dcalendar_proposals';

    protected $fillable = [
        'corr_id', 'sender', 'project_provider', 'project_uid', 'project_creator', 'title', 'duration_minutes',
        'candidates', 'status', 'chosen_start', 'event_id',
    ];

    protected function casts(): array
    {
        return ['candidates' => 'array', 'chosen_start' => 'immutable_datetime', 'duration_minutes' => 'integer'];
    }

    public function projectRef(): ProjectRef
    {
        return new ProjectRef($this->project_provider, $this->project_uid, $this->project_creator);
    }
}
