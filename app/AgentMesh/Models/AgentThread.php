<?php

namespace App\AgentMesh\Models;

use App\AgentMesh\ProjectRef;
use Illuminate\Database\Eloquent\Model;

class AgentThread extends Model
{
    protected $table = 'agent_threads';

    protected $fillable = [
        'thread_id', 'role', 'opener', 'project_key', 'project_ref', 'participants', 'topic', 'max_turns', 'max_wall_s',
        'materials_ref', 'state', 'close_reason', 'turns', 'pending_actions', 'first_turn_at', 'waiting_since', 'waited_seconds',
    ];

    protected function casts(): array
    {
        return [
            'project_ref' => 'array', 'participants' => 'array', 'max_turns' => 'integer', 'max_wall_s' => 'integer',
            'turns' => 'integer', 'pending_actions' => 'integer', 'first_turn_at' => 'datetime', 'waiting_since' => 'datetime', 'waited_seconds' => 'integer',
        ];
    }

    public function projectRef(): ProjectRef
    {
        return ProjectRef::fromArray($this->project_ref);
    }

    /** Endpoints this node accepts turns from in this thread. @return list<string> */
    public function allowedSenders(): array
    {
        return $this->role === 'participant'
            ? array_values(array_unique(array_merge([$this->opener], $this->participantEndpoints())))
            : $this->participantEndpoints();
    }

    /** @return list<string> */
    public function participantEndpoints(): array
    {
        return array_values(array_unique(array_map(
            fn (string $p) => substr($p, (int) strrpos($p, '@') + 1),
            (array) $this->participants,
        )));
    }

    /** Wall time used so far, without the time spent waiting for an approval. */
    public function wallSeconds(): int
    {
        if ($this->first_turn_at === null) {
            return 0;
        }
        $waiting = $this->waiting_since !== null ? (int) $this->waiting_since->diffInSeconds(now()) : 0;

        return max(0, (int) $this->first_turn_at->diffInSeconds(now()) - $this->waited_seconds - $waiting);
    }
}
