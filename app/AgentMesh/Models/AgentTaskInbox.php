<?php

namespace App\AgentMesh\Models;

use App\AgentMesh\ProjectRef;
use Illuminate\Database\Eloquent\Model;

class AgentTaskInbox extends Model
{
    protected $table = 'agent_task_inbox';

    protected $fillable = [
        'task_ref', 'project_key', 'project_ref', 'assigner', 'assigner_name', 'kind', 'title', 'description', 'due',
        'repo_hint', 'handler', 'local_ref', 'state', 'reject_reason', 'seq_in', 'seq_out', 'pending_handover',
    ];

    protected function casts(): array
    {
        return ['project_ref' => 'array', 'seq_in' => 'array', 'seq_out' => 'integer', 'pending_handover' => 'array'];
    }

    public function projectRef(): ProjectRef
    {
        return ProjectRef::fromArray($this->project_ref);
    }
}
