<?php

namespace App\AgentMesh\Policy;

use App\AgentMesh\Contracts\LocalRepoResolver;
use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Roster\ProjectRoster;
use Illuminate\Support\Facades\DB;
use InvalidArgumentException;

/**
 * The owner-confirmed local path for a project. The resolver only suggests; until the owner confirms, and again
 * whenever the roster's repo_hint changes, repo-scoped capabilities answer `repo_unlinked`, so a project creator
 * cannot point a member's agent at an unrelated local repo.
 */
class RepoBindings
{
    public function __construct(private ProjectRoster $roster) {}

    public function bound(ProjectRef $project): ?string
    {
        $row = DB::table('agent_repo_bindings')->where('project_key', $project->key())->first();
        if ($row === null || $row->repo_hint_at_confirm !== $this->roster->repoOf($project) || ! is_dir($row->path)) {
            return null;
        }

        return $row->path;
    }

    public function suggest(ProjectRef $project): ?string
    {
        $remote = $this->roster->repoOf($project);

        return $remote === null ? null : $this->resolver()->localPathFor($remote);
    }

    /** @throws InvalidArgumentException */
    public function confirm(ProjectRef $project, string $path): void
    {
        $real = realpath($path);
        if ($real === false || ! is_dir($real)) {
            throw new InvalidArgumentException('The path is not a directory.');
        }

        DB::table('agent_repo_bindings')->updateOrInsert(['project_key' => $project->key()], [
            'path' => $real,
            'repo_hint_at_confirm' => $this->roster->repoOf($project),
            'created_at' => now(),
            'updated_at' => now(),
        ]);
    }

    public function unbind(ProjectRef $project): void
    {
        DB::table('agent_repo_bindings')->where('project_key', $project->key())->delete();
    }

    /** @return list<array{project_ref: array, title: string, repo_hint: ?string, bound: ?string, suggested: ?string}> */
    public function overview(): array
    {
        $out = [];
        foreach (AgentRoster::query()->orderBy('title')->get() as $roster) {
            $project = $roster->projectRef();
            $out[] = [
                'project_ref' => $project->toArray(),
                'title' => $roster->title,
                'repo_hint' => $this->roster->repoOf($project),
                'bound' => $this->bound($project),
                'suggested' => $this->suggest($project),
            ];
        }

        return $out;
    }

    private function resolver(): LocalRepoResolver
    {
        return app()->bound(LocalRepoResolver::class) ? app(LocalRepoResolver::class) : app(GitRemoteRepoResolver::class);
    }
}
