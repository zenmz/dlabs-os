<?php

namespace App\Contracts;

/** Hands a repo and work over to the installed code tool; callers must check `App::bound()` first since there is no default implementation. */
interface CodeWorkbench
{
    /**
     * Prepares `$repoPath` to be opened and returns the core `projects` id representing it (passed to the tool window as `projectId`).
     */
    public function openRepo(string $repoPath): int;

    /**
     * @param  string  $externalRef  identity of this work in its origin system (e.g. task uid), used to reject a second push of the same work
     * @return array{id: int, created: bool}
     */
    public function pushTask(string $repoPath, string $title, ?string $description, string $externalRef): array;

    /**
     * Syncs changes onto work already linked to `$externalRef`; never creates work, so a node that only received a plan copy cannot silently grow an agent queue.
     *
     * @param  array{title?: string, description?: string|null, status?: string|null}  $changes
     * @return bool false = nothing linked to that ref (not an error)
     */
    public function syncTask(string $externalRef, array $changes): bool;

    /** Unlinks; the code-tool work stays since its worktree and branch are real. */
    public function detachTask(string $externalRef): void;
}
