<?php

namespace App\Widgets\AiChat\Models;

use Illuminate\Database\Eloquent\Concerns\HasUuids;
use Illuminate\Database\Eloquent\Model;

/** An action the owner assistant proposed; it runs only when the owner approves it in the panel. */
class AgentConfirmation extends Model
{
    use HasUuids;

    protected $table = 'ai_chat_agent_confirmations';

    protected $fillable = ['target', 'peer', 'capability', 'project_ref', 'args', 'summary', 'status', 'corr_id', 'result', 'decided_at'];

    protected function casts(): array
    {
        return ['project_ref' => 'array', 'args' => 'array', 'result' => 'array', 'decided_at' => 'datetime'];
    }
}
