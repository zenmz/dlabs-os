<?php

namespace App\AgentMesh\Models;

use Illuminate\Database\Eloquent\Model;

class AgentOutbound extends Model
{
    protected $table = 'agent_outbound';

    protected $primaryKey = 'corr_id';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $fillable = [
        'corr_id', 'recipient', 'kind', 'capability', 'project_key', 'project_ref', 'thread_id', 'turn',
        'status', 'reason', 'result', 'answered_at', 'deadline_at', 'expired_locally',
    ];

    protected function casts(): array
    {
        return ['project_ref' => 'array', 'result' => 'array', 'turn' => 'integer', 'answered_at' => 'datetime', 'deadline_at' => 'datetime', 'expired_locally' => 'boolean'];
    }
}
