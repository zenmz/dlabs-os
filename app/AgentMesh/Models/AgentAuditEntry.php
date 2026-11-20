<?php

namespace App\AgentMesh\Models;

use Illuminate\Database\Eloquent\Model;

class AgentAuditEntry extends Model
{
    protected $table = 'agent_audit_log';

    public $timestamps = false;

    protected $fillable = [
        'at', 'sender', 'project_key', 'project_provider', 'project_uid', 'project_creator', 'thread_id', 'corr_id',
        'message_id', 'kind', 'capability', 'input', 'decision', 'reason', 'owner_decision', 'result', 'summary', 'tools', 'cost',
    ];

    protected function casts(): array
    {
        return ['at' => 'datetime', 'tools' => 'array', 'cost' => 'float'];
    }
}
