<?php

namespace App\AgentMesh\Models;

use App\AgentMesh\ProjectRef;
use Illuminate\Database\Eloquent\Model;

class AgentInbound extends Model
{
    protected $table = 'agent_inbound';

    protected $fillable = [
        'sender', 'corr_id', 'agent_thread_id', 'kind', 'capability', 'project_key', 'project_ref', 'thread_id', 'turn', 'question',
        'args', 'args_hash', 'repo_path', 'state', 'reason', 'reply', 'reply_sent_at', 'attempts', 'waiting_since', 'deadline_at',
    ];

    protected function casts(): array
    {
        return ['project_ref' => 'array', 'args' => 'array', 'reply' => 'array', 'turn' => 'integer', 'attempts' => 'integer', 'reply_sent_at' => 'datetime', 'waiting_since' => 'datetime', 'deadline_at' => 'datetime'];
    }

    public function projectRef(): ProjectRef
    {
        return ProjectRef::fromArray($this->project_ref);
    }
}
