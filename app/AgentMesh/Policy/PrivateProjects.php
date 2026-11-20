<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\ProjectRef;
use Illuminate\Support\Facades\DB;

/** One private switch per project, stored by core so every package reads the same value. */
class PrivateProjects
{
    public function set(ProjectRef $project, bool $private): void
    {
        if ($private) {
            DB::table('agent_private_projects')->updateOrInsert(
                ['project_key' => $project->key()],
                ['created_at' => now(), 'updated_at' => now()],
            );
            app(ScopedTokens::class)->revokeProject($project);

            return;
        }

        DB::table('agent_private_projects')->where('project_key', $project->key())->delete();
    }

    public function isPrivate(ProjectRef $project): bool
    {
        return DB::table('agent_private_projects')->where('project_key', $project->key())->exists();
    }
}
