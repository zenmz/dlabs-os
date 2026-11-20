<?php

namespace App\AgentMesh\Models;

use Illuminate\Database\Eloquent\Model;

class AgentTaskOutbox extends Model
{
    protected $table = 'agent_task_outbox';

    protected $fillable = [
        'task_ref', 'assignee', 'project_key', 'state', 'status', 'progress', 'note', 'reason', 'accepted_by_app', 'seq_in', 'seq_out',
    ];

    protected function casts(): array
    {
        return ['progress' => 'integer', 'seq_in' => 'integer', 'seq_out' => 'integer'];
    }
}
