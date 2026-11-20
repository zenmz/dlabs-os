<?php

namespace App\Contracts;

/** Records work in the installed project tracker; callers must check `App::bound()` first. Deliberately has no `deleteTask`, since deletes would propagate to every node sharing the project. */
interface ProjectTracker
{
    /**
     * Tracker project whose repo is `$repoPath`, or null if no one tracks it.
     *
     * @return array{ref: string, name: string}|null
     */
    public function trackerFor(string $repoPath): ?array;

    /**
     * Containers that may hold work in that project, in display order and flattened (hierarchy is written into `name`).
     *
     * @return array<int, array{ref: string, name: string}>
     */
    public function containersFor(string $repoPath): array;

    /**
     * @param  string|null  $taskRef  null = never recorded (create new, `$containerRef` required);
     *                                set = update that one, `$containerRef` ignored
     * @param  array{title?: string, description?: string|null, status?: string|null}  $changes
     * @return array{ref: string, created: bool}|null null = the work no longer exists there
     */
    public function upsertTask(string $repoPath, ?string $taskRef, ?string $containerRef, array $changes): ?array;

    /** Unlinks on the tracker side; the tracker row stays. */
    public function detachTask(string $taskRef): void;

    /**
     * Plants a human-confirmed plan into the project of `$repoPath`: one transaction, never partial, idempotent per `$originRef#key`; new work always gets the initial status.
     * `parent` = key of an earlier row, the project container ref, or null (root, `module` only).
     * Rows planted earlier then deleted in the tracker (with descendants) are not recreated and go into `removed_keys`; `refs` only holds existing rows.
     *
     * @param  list<array{key: string, type: 'module'|'task', name: string, description?: string|null, parent?: string|null}>  $rows
     * @return array{created: bool, created_keys: list<string>, removed_keys: list<string>, refs: array<string, string>}|null null = repo not tracked
     *
     * @throws PlanRejected permanent rejection; retrying with the same input will not succeed
     * @throws \Throwable anything else is transient and may be retried
     */
    public function plantWork(string $repoPath, string $originRef, array $rows): ?array;

    /**
     * Read-only lookup in `$refs` order; a ref outside the project of `$repoPath` = `exists: false`.
     *
     * @param  list<string>  $refs
     * @return list<array{ref: string, name: string|null, status: 'todo'|'in_progress'|'review'|'blocked'|'done'|null, exists: bool}>|null null = repo not tracked
     *
     * @throws PlanRejected
     */
    public function workFor(string $repoPath, array $refs): ?array;
}
