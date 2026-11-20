<?php

namespace App\AgentMesh\Models;

use App\AgentMesh\ProjectRef;
use Illuminate\Database\Eloquent\Model;

class AgentRoster extends Model
{
    protected $table = 'agent_rosters';

    protected $primaryKey = 'project_key';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $fillable = ['project_key', 'provider', 'uid', 'creator', 'version', 'title', 'repo_hint', 'members'];

    protected function casts(): array
    {
        return ['version' => 'integer', 'members' => 'array'];
    }

    public function projectRef(): ProjectRef
    {
        return new ProjectRef($this->provider, $this->uid, $this->creator);
    }

    /** @return list<string> */
    public function memberIds(): array
    {
        return array_values(array_unique(array_merge(
            [$this->creator],
            array_column((array) $this->members, 'endpoint_id'),
        )));
    }
}
